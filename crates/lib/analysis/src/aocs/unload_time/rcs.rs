//! RCS でのアンロード（スラスタの配置から求める）。
//!
//! スラスタ i のトルクは `τ_i = (r_i − r_cm) × (F_i d̂_i)`（機体座標系。[`crate::aocs::thrusters`]）。角運動量 ĥ を捨てるには −ĥ 向きのトルクが要る。
//! **仮定: −ĥ 向きの成分 `c_i = τ_i · (−ĥ)` が正のスラスタをすべて同時に連続噴射する**（オン・オフだけで
//! −ĥ 向きのトルクを最大にする組み合わせ。パルス幅の調整や最適配分はしない）。
//! 捨てる向きのトルクは `T = Σ c_i`、時間 `t = H / T`、推薬 `m = Σ F_i t / (Isp_i g₀)`。
//! −ĥ と直交するトルクと正味の推力は打ち消さずに残るので、副作用として返す。
//! ĥ を与えなければ機体の正負の軸方向と対角方向をサンプルにする。捨てられない向きを優先し、全サンプルが可能なら時間か推薬で選ぶ。

use super::UnloadAssumption;
use crate::aocs::thrusters::{Thruster, ThrusterTorque, thruster_torques};
use crate::spec::AnalysisError;
use sat_astro::math::Vec3;
use sat_astro::rocket::{exhaust_velocity, mass_flow_kg_s};
use sat_units::typed::{Force, Mass, Qty, Time, Torque};
use serde::{Deserialize, Serialize};

/// RCS での結果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UnloadTimeRcs {
    /// 方向ごとの結果（`momentum_direction` を与えたらその 1 つ、無ければ機体の正負の軸方向と対角方向）
    pub directions: Vec<UnloadTimeRcsResult>,
    /// 最も時間がかかる方向（捨てられない方向があればそれ）
    pub worst: UnloadTimeRcsResult,
    /// 仮定（文は service が語彙で引く）
    pub assumption: UnloadAssumption,
}

/// 1 方向の結果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UnloadTimeRcsResult {
    /// 方向の名前（`"+x"` など。与えた方向なら `"given"`）
    pub label: String,
    /// 捨てる角運動量の向き ĥ（機体座標系の単位ベクトル。トルクは −ĥ 向き）
    pub momentum_direction: Vec3,
    /// −ĥ 向きのトルク
    #[serde(serialize_with = "sat_units::typed::TorqueKind::serialize")]
    pub torque: Qty<Torque>,
    /// −ĥ と直交して残るトルクの大きさ
    #[serde(serialize_with = "sat_units::typed::TorqueKind::serialize")]
    pub off_axis_torque: Qty<Torque>,
    /// 噴射するスラスタの正味の推力の大きさ（並進の副作用）
    pub net_force: Qty<Force>,
    /// 時間（この方向に捨てられるスラスタが無ければ `None`）
    pub time: Option<Qty<Time>>,
    /// 推薬の量（`time` が無ければ `None`）
    pub propellant: Option<Qty<Mass>>,
    /// 噴射するスラスタの ID
    pub thrusters: Vec<String>,
}

/// 1 方向（ĥ、単位ベクトル）で評価する。
fn evaluate(
    label: &str,
    h_hat: Vec3,
    momentum: f64,
    thrusters: &[Thruster],
    torques: &[ThrusterTorque],
) -> UnloadTimeRcsResult {
    let dump = -h_hat;
    let mut torque = Vec3::ZERO;
    let mut force = Vec3::ZERO;
    let mut used = Vec::new();
    let mut flow = 0.0; // Σ F / v_e [kg/s]（推薬の流量は sat_astro::rocket）
    for (t, tt) in thrusters.iter().zip(torques) {
        if tt.torque.dot(dump) > 0.0 {
            torque += tt.torque;
            force += tt.force;
            flow += mass_flow_kg_s(tt.thrust, exhaust_velocity(tt.isp));
            used.push(t.id.clone());
        }
    }
    let along = torque.dot(dump);
    let time = (along > 0.0).then_some(momentum / along);
    UnloadTimeRcsResult {
        label: label.to_owned(),
        momentum_direction: h_hat,
        torque: Qty::from_raw(along.max(0.0)),
        off_axis_torque: Qty::from_raw((torque - dump * along).norm()),
        net_force: Qty::from_raw(force.norm()),
        time: time.map(Qty::from_raw),
        propellant: time.map(|t| Qty::from_raw(flow * t)),
        thrusters: used,
    }
}

/// RCS でのアンロード時間を評価する。`momentum` [N·m·s]、`direction` は ĥ（機体、省略時は正負の軸方向と対角方向）。
/// 捨てられない方向を優先し、全サンプルが可能なら最も時間がかかる方向を選ぶ。
pub fn rcs_unload(
    momentum: f64,
    direction: Option<Vec3>,
    thrusters: &[Thruster],
    center_of_mass: Vec3,
) -> Result<UnloadTimeRcs, AnalysisError> {
    let directions = rcs_directions(momentum, direction, thrusters, center_of_mass)?;
    let worst = RcsCriterion::Time.worst(&directions)?.clone();
    Ok(UnloadTimeRcs {
        directions,
        worst,
        assumption: UnloadAssumption::RcsSimultaneousFiring,
    })
}

/// 全サンプルで捨てられるときの選択基準。
pub(in crate::aocs) enum RcsCriterion {
    Time,
    Propellant,
}

impl RcsCriterion {
    /// 捨てられない方向を優先し、指定した基準で最悪の方向を選ぶ。
    pub(in crate::aocs) fn worst(
        self,
        directions: &[UnloadTimeRcsResult],
    ) -> Result<&UnloadTimeRcsResult, AnalysisError> {
        let key = |r: &UnloadTimeRcsResult| match self {
            Self::Time => r.time.map_or(f64::INFINITY, Qty::value),
            Self::Propellant => r.propellant.map_or(f64::INFINITY, Qty::value),
        };
        directions
            .iter()
            .max_by(|a, b| key(a).total_cmp(&key(b)))
            .ok_or_else(|| AnalysisError::InvalidInput("No directions to evaluate".to_owned()))
    }
}

/// 指定された方向か、機体の軸方向と対角方向で時間と推薬を求める。
pub(in crate::aocs) fn rcs_directions(
    momentum: f64,
    direction: Option<Vec3>,
    thrusters: &[Thruster],
    center_of_mass: Vec3,
) -> Result<Vec<UnloadTimeRcsResult>, AnalysisError> {
    let torques = thruster_torques(thrusters, center_of_mass)?;
    let c = 3.0_f64.sqrt().recip();
    let cases = match direction {
        Some(d) => {
            let h = d.normalized().ok_or_else(|| {
                AnalysisError::InvalidInput("Momentum direction is a zero vector".to_owned())
            })?;
            vec![("given", h)]
        }
        None => vec![
            ("+x", Vec3::X),
            ("-x", -Vec3::X),
            ("+y", Vec3::Y),
            ("-y", -Vec3::Y),
            ("+z", Vec3::Z),
            ("-z", -Vec3::Z),
            ("+x+y+z", Vec3::new(c, c, c)),
            ("+x+y-z", Vec3::new(c, c, -c)),
            ("+x-y+z", Vec3::new(c, -c, c)),
            ("+x-y-z", Vec3::new(c, -c, -c)),
            ("-x+y+z", Vec3::new(-c, c, c)),
            ("-x+y-z", Vec3::new(-c, c, -c)),
            ("-x-y+z", Vec3::new(-c, -c, c)),
            ("-x-y-z", Vec3::new(-c, -c, -c)),
        ],
    };
    Ok(cases
        .into_iter()
        .map(|(label, h)| evaluate(label, h, momentum, thrusters, &torques))
        .collect())
}
