//! 日付つきの惑星間遷移（マヌーバの `transfer`）の結果と判定。遷移の計算は `sat_astro::transfer::dated_transfer`
//! （`plan` が呼ぶ）、ここは結果の量（C3・両端の超過速度・出発の赤緯・飛行時間・暦の出所）と、判定を作る。
//!
//! 判定（どちらも警告）:
//! - 出発の漸近線の赤緯の絶対値が駐車軌道面の上限 min(i, π − i) を超える: 軌道面を変えずには漸近線に出られない。
//! - 前のマヌーバを最初の軌道の元期から続けて数えると、そのマヌーバの終わりが出発の日より後になる
//!   （実行の順の時刻の置き方は [`super::history`] と同じ。待ちの時間はフェーズ（#9）で足す）。

use super::flyby::{self, FlybyResult};
use super::input::{DepartureProvider, PropulsionInput};
use super::sequence::{Leg, Sequence};
use crate::spec::{Check, Verdict, quantity_text};
use core::f64::consts::PI;
use sat_astro::ephem::EphemerisSource;
use sat_astro::time::Epoch;
use sat_units::typed::{Angle, Qty, SpecificEnergy, Time, Velocity};
use serde::{Deserialize, Serialize};

/// 日付つきの遷移の結果（マヌーバ 1 つ）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DatedTransferResult {
    /// マヌーバの ID
    pub maneuver: String,
    /// 出発の日・到着の日
    pub departure: Epoch,
    pub arrival: Epoch,
    /// 飛行時間（到着 − 出発）
    pub time_of_flight: Qty<Time>,
    /// 出発の特性エネルギー C3 = |v∞|²
    pub c3: Qty<SpecificEnergy>,
    /// 出発・到着の双曲線超過速度の大きさ
    pub v_inf_departure: Qty<Velocity>,
    pub v_inf_arrival: Qty<Velocity>,
    /// 出発の噴射を行うもの（`launcher` なら ΔV・推薬に出発の噴射を数えず、C3・赤緯は打ち上げの要求）
    pub departure_by: DepartureProvider,
    /// 出発の漸近線の赤緯（出発天体の赤道に対して）
    pub departure_declination: Qty<Angle>,
    /// 天体の位置の出所（出発・到着（と途中の通過）がすべて DE440 のときだけ `de440`。ΔV は出所で少し変わる）
    pub ephemeris: EphemerisSource,
    /// 途中のスイングバイの結果（日付の順。無ければ省く）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<FlybyResult>>"))]
    pub flybys: Vec<FlybyResult>,
}

/// 区間の日付つきの遷移の結果（日付の無いマヌーバは `None`）。
pub(super) fn result(leg: &Leg<'_>) -> Option<DatedTransferResult> {
    let d = leg.planned.dated.as_ref()?;
    let t = leg.maneuver.transfer.as_ref()?;
    Some(DatedTransferResult {
        maneuver: leg.maneuver.id.clone(),
        departure: t.departure,
        arrival: t.arrival,
        time_of_flight: Qty::from_raw(d.transfer_time_s),
        c3: Qty::from_raw(d.c3_m2_s2),
        v_inf_departure: Qty::from_raw(d.v_inf_departure_m_s.norm()),
        v_inf_arrival: Qty::from_raw(d.v_inf_arrival_m_s.norm()),
        departure_by: t.departure_by,
        departure_declination: Qty::from_raw(d.departure_declination_rad),
        ephemeris: d.ephemeris,
        flybys: flyby::results(d, t),
    })
}

/// `i` 番目のマヌーバの始まりの時刻（最初の軌道の元期からの経過 [s]。前のマヌーバの終わり。最初は 0）。
fn start_s(seq: &Sequence<'_>, i: usize) -> f64 {
    let Some(prev) = i.checked_sub(1).and_then(|p| seq.legs.get(p)) else {
        return 0.0;
    };
    seq.history
        .segments
        .iter()
        .rev()
        .find(|s| s.maneuver.as_deref() == Some(prev.maneuver.id.as_str()))
        .map_or(0.0, |s| s.start.value())
}

/// 出発の赤緯が駐車軌道面の範囲を超えるとき、その上限 [rad] を返す。
pub(super) fn exceeded_declination_limit(
    declination_rad: f64,
    inclination_rad: f64,
) -> Option<f64> {
    let limit = inclination_rad.min(PI - inclination_rad);
    (declination_rad.abs() > limit).then_some(limit)
}

/// `i` 番目のマヌーバの日付つきの遷移の判定（日付の無いマヌーバは空）。
pub(super) fn checks(seq: &Sequence<'_>, input: &PropulsionInput, i: usize) -> Vec<Check> {
    let Some(leg) = seq.legs.get(i) else {
        return Vec::new();
    };
    let (Some(d), Some(t)) = (leg.planned.dated.as_ref(), leg.maneuver.transfer.as_ref()) else {
        return Vec::new();
    };
    // 通過の判定は、出発の噴射を誰が行うかによらない
    let mut out = flyby::checks(leg.maneuver.id.as_str(), d, t);
    // 打ち上げ機が出発の軌道まで送るときは、駐車軌道の面も、前のマヌーバが終わる時刻も効かない
    if leg.planned.launcher_departure {
        return out;
    }
    if let Some(limit) = exceeded_declination_limit(
        d.departure_declination_rad,
        leg.planned.from.inclination_rad,
    ) {
        let id = leg.maneuver.id.as_str();
        let (title, what) = if d.parent_child && leg.planned.to.central != d.parent {
            // 親 → 子: 出発は駐車軌道の近点で、軌道面が子のその日の位置を含まなければ届かない
            (
                "Target body declination",
                format!("The target body of {id} is at a declination of"),
            )
        } else {
            (
                "Departure asymptote declination",
                format!("The departure asymptote of {id} has a declination of"),
            )
        };
        out.push(Check::new(
            "dated_transfer_plane",
            title,
            Verdict::Warning,
            format!(
                "{what} {} in magnitude, above the parking orbit's declination limit of {}, so a plane change outside this estimate is needed",
                quantity_text::<Angle>(d.departure_declination_rad.abs()),
                quantity_text::<Angle>(limit),
            ),
        ));
    }
    let ready: Epoch = input.initial_orbit.epoch.plus_seconds(start_s(seq, i));
    if ready.seconds_since(t.departure) > 0.0 {
        out.push(Check::new(
            "dated_transfer_timing",
            "Departure date",
            Verdict::Warning,
            format!(
                "The maneuvers before {} end at {} when laid end to end from the first orbit epoch, which is {} after the departure date {}",
                leg.maneuver.id,
                ready.to_iso(),
                quantity_text::<Time>(ready.seconds_since(t.departure)),
                t.departure.to_iso(),
            ),
        ));
    }
    out
}
