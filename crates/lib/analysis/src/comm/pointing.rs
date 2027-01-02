//! 地上局を追う関節に載せたアンテナの、指向のずれと指向損失。
//!
//! - 1 日の時系列の各サンプルで、関節の則（`crate::joint`。追うのは見えている局のうち仰角が最も高い局）に従ってアンテナのボアサイトを回し、
//!   追っている局の方向とのなす角をずれとする。可動範囲の端と、1 軸で合わせきれない角度がここに出る。
//! - 損失はビームの主軸の近くの放物線近似 `12·(θ/θ₃dB)²` dB（`θ₃dB` は半値全幅。半分の角度で 3 dB）。局ごとに、追っている間の最大のずれで求める。
//! - 駆動の角速度の上限があるときは、接触の始めに局へ向き直して追い付くまでの間を数えない。追い付く前に終わった接触は、回数だけを出す
//!   （どの接触も追い付かなければ、すべての時間を数える）。
//!
//! 回線の計算はこの損失を `RfLinkParams::pointing_loss_db` として受け取る。書いた指向損失があるときは使わない（どちらを使うかは射影が決める）。

use crate::joint::{JointChain, JointPose, ThermalJoint};
use crate::spec::{AnalysisError, Check, Verdict, quantity_text};
use sat_astro::ground::{GroundStation, station_in_view};
use sat_astro::math::Vec3;
use sat_astro::timeline::{TimelineSpec, build};
use sat_units::typed::{Angle, Decibel, Qty};
use serde::{Deserialize, Serialize};

/// 追い付いたとみなす、上限のある角度と則の角度の差 [rad]。
const CAUGHT_UP: f64 = 1e-6;

/// 関節に載せたアンテナ 1 つ。
#[derive(Debug, Clone)]
pub struct AntennaPointing {
    /// アンテナの部品の ID（`joints` の `parts` のどれかにある）
    pub id: String,
    /// 書かれた姿勢でのボアサイト（機体座標。長さは問わない）
    pub boresight: Vec3,
    /// ビームの半値全幅
    pub beamwidth: Qty<Angle>,
    /// アンテナを動かす関節（親も含む）
    pub joints: Vec<ThermalJoint>,
    /// 関節が追う局
    pub stations: Vec<GroundStation>,
    pub timeline: TimelineSpec,
}

/// 1 局の指向のずれ。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StationPointing {
    /// 追っている間の最大のずれ
    pub max_error: Qty<Angle>,
    pub beamwidth: Qty<Angle>,
    /// 最大のずれでの損失
    pub loss_db: Decibel,
    /// 局を追った回数
    pub contacts: u32,
    /// そのうち、駆動が追い付かないまま終わった回数
    pub missed: u32,
}

/// 指向損失を求めた結果か、求められなかった理由。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PointingResult {
    Derived(StationPointing),
    /// 期間の中で、アンテナがこの局を追うことが無い（局が見えないか、いつも別の局の仰角が高い）
    NotTracked,
    /// 入力が足りない（`needs` が要るもの）
    NotDerived {
        needs: String,
    },
}

/// 回線 × 局の指向損失の出どころ（結果の判定の文に使う）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LinkPointing {
    pub link: String,
    pub station: String,
    /// アンテナの部品の ID
    pub antenna: String,
    pub result: PointingResult,
}

/// ずれ `error` [rad] の指向損失 [dB]（半値全幅 `beamwidth` [rad]）。**指向損失の式はここだけ。**
pub fn pointing_loss_db(error: f64, beamwidth: f64) -> f64 {
    12.0 * (error / beamwidth).powi(2)
}

/// 1 局を追い続けている間のサンプル。
struct Contact {
    station: usize,
    /// サンプルごとの（ずれ [rad]、駆動が追い付いているか）
    samples: Vec<(f64, bool)>,
}

impl Contact {
    /// 初めて追い付いたサンプルから後（追い付かなければ `None`）。
    fn settled(&self) -> Option<&[(f64, bool)]> {
        let first = self.samples.iter().position(|(_, caught_up)| *caught_up)?;
        Some(&self.samples[first..])
    }
}

/// 局ごと（[`AntennaPointing::stations`] の順）の指向のずれ。追うことの無い局は `None`。
pub fn station_pointing(
    input: &AntennaPointing,
) -> Result<Vec<Option<StationPointing>>, AnalysisError> {
    let beamwidth = input.beamwidth.value();
    if !(beamwidth.is_finite() && beamwidth > 0.0) {
        return Err(AnalysisError::InvalidInput(format!(
            "The beamwidth of antenna {} must be positive",
            input.id
        )));
    }
    let Some(boresight) = input.boresight.normalized() else {
        return Err(AnalysisError::InvalidInput(format!(
            "The boresight of antenna {} is a zero vector",
            input.id
        )));
    };
    let contacts = contacts(input, boresight)?;
    Ok((0..input.stations.len())
        .map(|i| {
            let of_station: Vec<&Contact> = contacts.iter().filter(|c| c.station == i).collect();
            summarize(&of_station, beamwidth)
        })
        .collect())
}

fn summarize(contacts: &[&Contact], beamwidth: f64) -> Option<StationPointing> {
    if contacts.is_empty() {
        return None;
    }
    let settled: Vec<_> = contacts.iter().filter_map(|c| c.settled()).collect();
    let missed = contacts.len() - settled.len();
    let counted = if settled.is_empty() {
        contacts.iter().map(|c| c.samples.as_slice()).collect()
    } else {
        settled
    };
    let samples = counted.into_iter().flatten();
    let worst = samples.map(|(error, _)| *error).fold(0.0, f64::max);
    Some(StationPointing {
        max_error: Qty::from_raw(worst),
        beamwidth: Qty::from_raw(beamwidth),
        loss_db: pointing_loss_db(worst, beamwidth).into(),
        contacts: contacts.len() as u32,
        missed: missed as u32,
    })
}

/// 時系列を、同じ局を追い続ける区間に分ける。
fn contacts(input: &AntennaPointing, boresight: Vec3) -> Result<Vec<Contact>, AnalysisError> {
    let chain = |joints: &[ThermalJoint]| {
        JointChain::new("Antenna", joints, std::iter::once(input.id.as_str()))
    };
    let driven = chain(&input.joints)?;
    let mut unlimited = input.joints.clone();
    for joint in &mut unlimited {
        joint.max_rate = None;
    }
    let ideal = chain(&unlimited)?;
    let samples = build(&input.timeline)?;
    let poses = driven.over(samples.iter().map(|s| (s.t_s, s)));
    let targets = ideal.over(samples.iter().map(|s| (s.t_s, s)));
    let mut out: Vec<Contact> = Vec::new();
    let mut previous = None;
    for ((s, pose), target) in samples.iter().zip(&poses).zip(&targets) {
        let seen = station_in_view(&input.stations, s.central, s.epoch, s.r_eci);
        let station = seen.map(|v| v.station);
        if let Some(seen) = seen {
            let direction = s.to_body(seen.direction_eci);
            let error = driven.normal(0, boresight, pose).angle_to(direction);
            let sample = (error, caught_up(pose, target));
            match out.last_mut().filter(|_| previous == station) {
                Some(contact) => contact.samples.push(sample),
                None => out.push(Contact {
                    station: seen.station,
                    samples: vec![sample],
                }),
            }
        }
        previous = station;
    }
    Ok(out)
}

fn caught_up(pose: &[JointPose], target: &[JointPose]) -> bool {
    let turned = |(a, b): (&JointPose, &JointPose)| {
        sat_astro::math::joint::wrap_half_turn(a.angle - b.angle).abs()
    };
    pose.iter().zip(target).map(turned).all(|d| d <= CAUGHT_UP)
}

/// 回線 × 局ごとの、指向損失の出どころの判定（key は `pointing:<回線>@<局>`）。ずれがビームの半値の外（3 dB を超える）、追い付かない接触がある、
/// 損失を求められない、のどれかなら警告。
pub fn pointing_checks(links: &[LinkPointing]) -> Vec<Check> {
    links.iter().map(pointing_check).collect()
}

fn pointing_check(link: &LinkPointing) -> Check {
    let antenna = &link.antenna;
    let (verdict, detail) = match &link.result {
        PointingResult::Derived(p) => {
            let mut detail = format!(
                "Pointing loss {}: antenna {antenna} follows the station with a joint, and its largest pointing error over a day is {} (half-power beamwidth {})",
                quantity_text::<Decibel>(p.loss_db.value()),
                quantity_text::<Angle>(p.max_error.value()),
                quantity_text::<Angle>(p.beamwidth.value()),
            );
            if p.missed > 0 {
                detail.push_str(&format!(
                    ". In {} of {} contacts the drive does not reach the station before the contact ends",
                    p.missed, p.contacts
                ));
            }
            let outside = p.max_error.value() > p.beamwidth.value() / 2.0;
            if outside {
                detail.push_str(". The error is outside the half-power beam, where the loss is only an estimate");
            }
            let verdict = if outside || p.missed > 0 {
                Verdict::Warning
            } else {
                Verdict::Ok
            };
            (verdict, detail)
        }
        PointingResult::NotTracked => (
            Verdict::Warning,
            format!(
                "Antenna {antenna} never turns to this station in a day (the station is not in view, or another one is always higher), so no pointing loss is counted"
            ),
        ),
        PointingResult::NotDerived { needs } => (
            Verdict::Warning,
            format!(
                "Antenna {antenna} follows the station with a joint, but no pointing loss is counted: it needs {needs}. Or write the link's `pointing_loss`"
            ),
        ),
    };
    Check::new(
        &sat_checkkey::link_pointing(&link.link, &link.station),
        &format!("{}@{} antenna pointing", link.link, link.station),
        verdict,
        detail,
    )
}

#[cfg(test)]
mod tests;
