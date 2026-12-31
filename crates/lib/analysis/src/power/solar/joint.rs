//! 太陽電池の面を動かす 1 軸の関節（駆動機構つきのパドル）。**サンプルでのパネルの法線を決めるのは
//! [`SolarArray::panel_normals`] だけ**で、`R(axis, θ)·normal`（θ はそのサンプルの機体座標の太陽方向から決まる角度）。
//!
//! 角度の則（太陽追尾・固定）は [`crate::joint`] が持ち、熱・センサの視野と共有する。
//!
//! 面や箱を動かす関節は 1 つです（連鎖に複数あれば射影が不足入力にします）。影の姿勢にも同じ角度を使います。

use super::{SolarArray, SolarPanel};
use crate::joint::{JointDrive, JointLaws, SolarJointLaw, SolarJointRange, check_law_ids};
use crate::spec::{AnalysisError, Check, Verdict};
use sat_astro::math::Vec3;
use sat_astro::math::joint::{rotate_about, wrap_half_turn};
use sat_units::typed::{Angle, AngularVelocity, Qty};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// 太陽電池の面を動かす関節 1 つ。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SolarJoint {
    /// 関節を持つ部品の ID（出力の内訳に使う）
    pub id: String,
    /// 回転軸（機体座標。長さは問わない）
    pub axis: Vec3,
    pub law: SolarJointLaw,
    /// 動ける範囲。省略は制限なし
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<SolarJointRange>,
    /// 駆動の角速度の上限。省略は制限なし（いつも追い付く）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub max_rate: Option<Qty<AngularVelocity>>,
    /// この関節で動くパネル（`SolarArray::panels` の ID）
    pub panels: Vec<String>,
    /// この関節で動く影の幾何。箱の情報がない入力では省略
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub motion: Option<SolarJointMotion>,
}

impl SolarJoint {
    /// 太陽追尾の関節に掛かる角速度の上限（一定の角度の関節と、上限の無い関節は `None`）。
    pub(crate) fn tracking_rate(&self) -> Option<Qty<AngularVelocity>> {
        self.max_rate
            .filter(|_| matches!(self.law, SolarJointLaw::SunTracking { .. }))
    }

    fn drive(&self) -> JointDrive {
        JointDrive {
            axis: self.axis,
            range: self.range,
            max_rate: self.max_rate,
        }
    }
}

/// 影の箱を回す中心と、関節に従って動く箱。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SolarJointMotion {
    /// 関節を持つ部品の原点（機体座標）[m]
    pub pivot: Vec3,
    /// この関節で動く箱（関節を持つ部品自身と、取り付けた部品）
    pub boxes: Vec<String>,
}

/// 関節の角度の最小・最大（出力）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointAngleSummary {
    /// 関節を持つ部品の ID
    pub id: String,
    pub min: Qty<Angle>,
    pub max: Qty<Angle>,
    /// サンプルの間の角速度の大きさの最大（時系列の全サンプルを使うときだけ。サンプルが 1 つなら省く）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub peak_rate: Option<Qty<AngularVelocity>>,
}

/// 時系列を順に進めるときの関節の角度（太陽が軸の方向にあって角度が決まらないときに 1 つ前の角度を保ち、角速度の上限を
/// 1 つ前の時刻から掛けるための記憶）。
#[derive(Debug, Clone)]
pub struct JointState {
    /// 使う則（[`SolarArray::joints`] の順）
    laws: Vec<SolarJointLaw>,
    angles: Vec<f64>,
    /// 則の求める角度までの差 [rad]（角速度の上限で追い付いていないとき正）
    lags: Vec<f64>,
    /// 今の角度の時刻 [s]（進める前は `None`）
    t_s: Option<f64>,
}

impl JointState {
    /// 則の求める角度に追い付いていない差 [rad]（[`SolarArray::joints`] の順）。
    pub(super) fn lags(&self) -> &[f64] {
        &self.lags
    }

    /// 今の角度 [rad]（[`SolarArray::joints`] の順）。
    pub fn angles(&self) -> &[f64] {
        &self.angles
    }

    /// 関節 `i` に使う則。
    pub(super) fn law(&self, i: usize) -> &SolarJointLaw {
        &self.laws[i]
    }
}

impl SolarArray {
    /// `laws` を重ねた、関節ごとの則（[`SolarArray::joints`] の順）。
    pub(crate) fn laws_with(&self, laws: &JointLaws) -> Vec<SolarJointLaw> {
        self.joints
            .iter()
            .map(|j| laws.get(&j.id).unwrap_or(&j.law).clone())
            .collect()
    }

    /// 関節の則に `laws`（あるモードで違う則）を重ねた組。
    pub(crate) fn with_laws(&self, laws: &JointLaws) -> Self {
        let mut array = self.clone();
        for (joint, law) in array.joints.iter_mut().zip(self.laws_with(laws)) {
            joint.law = law;
        }
        array
    }

    /// 角速度の上限を外した組（いつも追い付く）。
    pub(crate) fn without_rate_limits(&self) -> Self {
        let mut array = self.clone();
        for joint in &mut array.joints {
            joint.max_rate = None;
        }
        array
    }

    /// 関節の最初の角度。
    pub fn joint_state(&self) -> JointState {
        self.joint_state_with(&JointLaws::new())
    }

    /// `laws`（あるモードで違う則）を重ねた関節の、最初の角度。
    pub(crate) fn joint_state_with(&self, laws: &JointLaws) -> JointState {
        let laws = self.laws_with(laws);
        JointState {
            angles: self
                .joints
                .iter()
                .zip(&laws)
                .map(|(j, law)| law.initial_angle(j.range))
                .collect(),
            lags: vec![0.0; laws.len()],
            t_s: None,
            laws,
        }
    }

    /// モードの則の検査（関節の ID と、軸と範囲に対する則の値）。
    pub(crate) fn validate_laws(&self, laws: &JointLaws) -> Result<(), AnalysisError> {
        check_law_ids(laws, self.joints.iter().map(|j| j.id.as_str()), "Solar")?;
        self.joints
            .iter()
            .filter_map(|j| Some((j, laws.get(&j.id)?)))
            .try_for_each(|(j, law)| law.validate(&j.drive(), "Solar", &j.id))
    }

    /// 時系列の次のサンプル（時刻 `t_s` [s]）へ進める（機体座標の太陽方向 `sun_dir_body`。長さは問わない）。
    pub fn advance_joints(&self, state: &mut JointState, t_s: f64, sun_dir_body: Vec3) {
        let dt = state.t_s.replace(t_s).map(|last| t_s - last);
        for (i, (joint, law)) in self.joints.iter().zip(&state.laws).enumerate() {
            let step = law.step(&joint.drive(), sun_dir_body, state.angles[i], dt);
            state.angles[i] = step.angle;
            state.lags[i] = step.lag;
        }
    }

    /// 関節の今の角度でのパネルごとの法線（機体座標。長さは入力のまま）。関節の無いパネルは入力の法線。
    pub fn panel_normals(&self, state: &JointState) -> Vec<Vec3> {
        self.panels
            .iter()
            .map(|p| self.moved_normal(p, state))
            .collect()
    }

    fn moved_normal(&self, panel: &SolarPanel, state: &JointState) -> Vec3 {
        self.joints
            .iter()
            .zip(&state.angles)
            .find(|(j, _)| j.panels.contains(&panel.id))
            .map_or(panel.normal, |(j, &angle)| {
                rotate_about(j.axis, angle, panel.normal)
            })
    }

    /// 関節の入力の検査（軸・向ける方向・範囲・一定の角度、動かすパネルが入力にあること、関節の ID・パネル・箱が重ならないこと）。
    pub(super) fn validate_joints(&self) -> Result<(), AnalysisError> {
        let mut ids = BTreeSet::new();
        let mut moved = BTreeSet::new();
        let mut moved_boxes = BTreeSet::new();
        for j in &self.joints {
            j.law.validate(&j.drive(), "Solar", &j.id)?;
            if !ids.insert(j.id.as_str()) {
                return Err(AnalysisError::InvalidInput(format!(
                    "Solar joint ID {} is duplicated",
                    j.id
                )));
            }
            for id in j.motion.iter().flat_map(|motion| &motion.boxes) {
                if !moved_boxes.insert(id.as_str()) {
                    return Err(AnalysisError::InvalidInput(format!(
                        "Solar joint motion lists shadow box {id} more than once"
                    )));
                }
            }
            for id in &j.panels {
                if !self.panels.iter().any(|p| p.id == *id) {
                    return Err(AnalysisError::InvalidInput(format!(
                        "Solar joint {} moves panel {id}, which is not in the array",
                        j.id
                    )));
                }
                if !moved.insert(id.as_str()) {
                    return Err(AnalysisError::InvalidInput(format!(
                        "Solar panel {id} is moved by more than one joint"
                    )));
                }
            }
        }
        Ok(())
    }
}

/// 時系列に沿った関節の角度 [rad]（サンプルごと）。
#[derive(Debug, Clone)]
pub struct JointTrace {
    /// 関節を持つ部品の ID
    pub id: String,
    pub angle: Vec<f64>,
    /// 則の求める角度に追い付いていない差 [rad]（追い付いていれば 0）
    pub lag: Vec<f64>,
    /// 可動範囲が無く、±180° をまたいで回るか（角速度を近いほうの向きの差で測る）
    pub wraps: bool,
}

impl JointTrace {
    /// `array` の関節ごとの空の時系列（`capacity` サンプル分の余地つき）。
    pub(crate) fn empty(array: &SolarArray, capacity: usize) -> Vec<Self> {
        array
            .joints
            .iter()
            .map(|j| Self {
                id: j.id.clone(),
                angle: Vec::with_capacity(capacity),
                lag: Vec::with_capacity(capacity),
                wraps: j.range.is_none(),
            })
            .collect()
    }

    /// 今の角度と遅れをサンプルとして足す。
    pub(crate) fn push(traces: &mut [Self], state: &JointState) {
        for ((trace, &angle), &lag) in traces.iter_mut().zip(&state.angles).zip(state.lags()) {
            trace.angle.push(angle);
            trace.lag.push(lag);
        }
    }

    /// `mask` が真のサンプル（`None` ならすべて）での最小・最大。サンプルが無ければ 0。
    pub fn summary(&self, mask: Option<&[bool]>) -> JointAngleSummary {
        let mut kept = self
            .angle
            .iter()
            .enumerate()
            .filter(|(k, _)| mask.is_none_or(|m| m.get(*k).copied().unwrap_or(false)))
            .map(|(_, a)| *a);
        let first = kept.next().unwrap_or(0.0);
        let (min, max) = kept.fold((first, first), |(lo, hi), a| (lo.min(a), hi.max(a)));
        JointAngleSummary {
            id: self.id.clone(),
            min: Qty::from_raw(min),
            max: Qty::from_raw(max),
            peak_rate: None,
        }
    }

    /// 時刻 `t` [s] の全サンプルでの最小・最大と、サンプルの間の角速度の最大。
    pub fn summary_with_rate(&self, t: &[f64]) -> JointAngleSummary {
        let peak = t
            .windows(2)
            .zip(self.angle.windows(2))
            .filter(|(t, _)| t[1] > t[0])
            .map(|(t, a)| {
                let turned = a[1] - a[0];
                let turned = if self.wraps {
                    wrap_half_turn(turned)
                } else {
                    turned
                };
                turned.abs() / (t[1] - t[0])
            })
            .reduce(f64::max);
        JointAngleSummary {
            peak_rate: peak.map(Qty::from_raw),
            ..self.summary(None)
        }
    }
}

/// 関節で動く太陽電池があることと、そのときの影・書かれた姿勢の扱いの注意（`key = "joint_pose"`）。関節が無ければ `None`。
/// 電源の解析の結果（`checks`）が載せる。
pub fn joint_check(array: &SolarArray) -> Option<Check> {
    if array.joints.is_empty() {
        return None;
    }
    let ids = array
        .joints
        .iter()
        .map(|j| j.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let shadows = if !array.shadowing.as_ref().is_some_and(|s| s.is_enabled()) {
        "Part shadows are disabled or unavailable"
    } else if array.joints.iter().any(|j| j.motion.is_some()) {
        "Shadows between parts follow the joint pose (tracking angles are quantised for shadows)"
    } else {
        "Part shadows use the supplied box poses (no joint motion was supplied for the boxes)"
    };
    let limited: Vec<&str> = array
        .joints
        .iter()
        .filter(|j| j.tracking_rate().is_some())
        .map(|j| j.id.as_str())
        .collect();
    let rate = if limited.is_empty() {
        String::new()
    } else {
        format!(
            " The angle of {} turns no faster than its `max_rate`.",
            limited.join(", ")
        )
    };
    Some(Check::new(
        "joint_pose",
        "Joint pose",
        Verdict::Ok,
        format!(
            "Power uses the joint angle on {ids} for solar incidence.{rate} {shadows}. Thermal external heating (direct solar, albedo, \
             planetary infrared, the direct-solar shadows between parts, covered and facing faces and emission to space) follows the joint too. Thermal \
             internal view factors, enclosure radiation, conduction and the thermal image use the written pose. \
             The headline mass properties and RCS unloading apply the angle of a fixed joint and keep a tracking one at the written pose; the attitude analyses (slew time, reaction wheel \
             unloading frequency, disturbance torques) take the worst case over the range of a tracking joint, the areas of the aerodynamic and solar-pressure torques follow the angle at each time, and interference and cone \
             clearance sweep the joint range and report overlaps and cone intrusions at other angles"
        ),
    ))
}

/// 関節の角度の系列（`joint:<部品の ID>`。`subject` は関節を持つ部品）。
pub fn joint_angle_channels(traces: &[JointTrace]) -> Vec<crate::spec::Channel> {
    use crate::spec::{Channel, ChannelKind};
    traces
        .iter()
        .map(|t| {
            Channel::of::<Angle>(
                format!("joint:{}", t.id),
                ChannelKind::JointAngle,
                t.angle.clone(),
            )
            .about(&t.id)
        })
        .collect()
}
