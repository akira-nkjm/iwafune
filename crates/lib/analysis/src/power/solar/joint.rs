//! 太陽電池の面を動かす 1 軸の関節（駆動機構つきのパドル）。**サンプルでのパネルの法線を決めるのは
//! [`SolarArray::panel_normals`] だけ**で、`R(axis, θ)·normal`（θ はそのサンプルの機体座標の太陽方向から決まる角度）。
//!
//! - 軸・向ける方向・法線は同じ座標系（機体座標、有効な形態の姿勢）。角度 θ は軸まわりの右手系の回転で、`θ = 0` が書かれた姿勢。
//! - `SunTracking`: `R(axis, θ)·track` を太陽方向に最も近づける θ（軸に垂直な面へ射影した 2 つのなす角。
//!   `sat_astro::math::joint::align_angle`）。太陽が軸の方向にあって角度が決まらないときは 1 つ前のサンプルの角度を保つ
//!   （最初のサンプルは 0。範囲があれば範囲に収める）。範囲があれば、範囲の中で理想に最も近い角度（`clamp_angle`）。
//!   蝕の間も幾何のとおりに追う（太陽方向は日照率に関わらず時系列に入っている）。
//! - `Fixed`: 一定の角度。
//!
//! 面や箱を動かす関節は 1 つです（連鎖に複数あれば射影が不足入力にします）。影の姿勢にも同じ角度を使います。

use super::{SolarArray, SolarPanel};
use crate::spec::{AnalysisError, Check, Verdict};
use sat_astro::math::Vec3;
use sat_astro::math::joint::{align_angle, clamp_angle, rotate_about};
use sat_units::typed::{Angle, Qty};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// 関節の角度を決める則。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SolarJointLaw {
    /// 部品座標（ここでは機体座標）の方向 `track` を太陽に向ける
    SunTracking { track: Vec3 },
    /// 一定の角度
    Fixed { angle: Qty<Angle> },
}

/// 動ける角度の範囲（`min < max`）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SolarJointRange {
    pub min: Qty<Angle>,
    pub max: Qty<Angle>,
}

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
    /// この関節で動くパネル（`SolarArray::panels` の ID）
    pub panels: Vec<String>,
    /// この関節で動く影の幾何。箱の情報がない入力では省略
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub motion: Option<SolarJointMotion>,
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
}

/// 時系列を順に進めるときの関節の角度（太陽が軸の方向にあって角度が決まらないとき、1 つ前の角度を保つための記憶）。
#[derive(Debug, Clone)]
pub struct JointState {
    angles: Vec<f64>,
}

impl JointState {
    /// 今の角度 [rad]（[`SolarArray::joints`] の順）。
    pub fn angles(&self) -> &[f64] {
        &self.angles
    }
}

impl SolarJointLaw {
    /// 最初の角度。太陽追尾は 0 を可動範囲に収める。
    pub(crate) fn initial_angle(&self, range: Option<SolarJointRange>) -> f64 {
        match self {
            Self::Fixed { angle } => angle.value(),
            Self::SunTracking { .. } => fit(range, 0.0),
        }
    }

    /// 太陽方向に対する角度。角度が決まらなければ直前の角度を保つ。
    pub(crate) fn angle_for(
        &self,
        axis: Vec3,
        range: Option<SolarJointRange>,
        sun: Vec3,
        previous: f64,
    ) -> f64 {
        match self {
            Self::Fixed { angle } => angle.value(),
            Self::SunTracking { track } => {
                align_angle(axis, *track, sun).map_or(previous, |ideal| fit(range, ideal))
            }
        }
    }

    /// 軸と角度の則の入力を検査する。
    pub(crate) fn validate(
        &self,
        axis: Vec3,
        range: Option<SolarJointRange>,
        kind: &str,
        id: &str,
    ) -> Result<(), AnalysisError> {
        let bad = |what: &str| {
            Err(AnalysisError::InvalidInput(format!(
                "{kind} joint {id} {what}"
            )))
        };
        if axis.normalized().is_none() {
            return bad("axis is a zero vector");
        }
        if let SolarJointLaw::SunTracking { track } = self
            && track.normalized().is_none()
        {
            return bad("track is a zero vector");
        }
        if let Some(r) = range {
            let (min, max) = (r.min.value(), r.max.value());
            if !(min.is_finite() && max.is_finite() && min < max) {
                return bad("range needs min < max");
            }
        }
        if let SolarJointLaw::Fixed { angle } = self
            && !fixed_angle_allowed(*angle, range)
        {
            return bad("angle is outside its range");
        }
        Ok(())
    }
}

/// `fixed` の関節の角度が使えるか（有限で、範囲があればその中）。**この判定はここだけ**（電源と熱の検査と、質量特性と姿勢の射影が共有する）。
pub fn fixed_angle_allowed(angle: Qty<Angle>, range: Option<SolarJointRange>) -> bool {
    let a = angle.value();
    a.is_finite() && range.is_none_or(|r| a >= r.min.value() && a <= r.max.value())
}

/// 理想の角度を可動範囲に収める。
fn fit(range: Option<SolarJointRange>, ideal: f64) -> f64 {
    range.map_or(ideal, |r| clamp_angle(ideal, r.min.value(), r.max.value()))
}

impl SolarArray {
    /// 関節の最初の角度。
    pub fn joint_state(&self) -> JointState {
        JointState {
            angles: self
                .joints
                .iter()
                .map(|j| j.law.initial_angle(j.range))
                .collect(),
        }
    }

    /// 時系列の次のサンプルへ進める（機体座標の太陽方向 `sun_dir_body`。長さは問わない）。
    pub fn advance_joints(&self, state: &mut JointState, sun_dir_body: Vec3) {
        for (joint, angle) in self.joints.iter().zip(&mut state.angles) {
            *angle = joint
                .law
                .angle_for(joint.axis, joint.range, sun_dir_body, *angle);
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
            j.law.validate(j.axis, j.range, "Solar", &j.id)?;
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
}

impl JointTrace {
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
    Some(Check::new(
        "joint_pose",
        "Joint pose",
        Verdict::Ok,
        format!(
            "Power uses the joint angle on {ids} for solar incidence. {shadows}. Thermal external heating (direct solar, albedo, \
             planetary infrared, the direct-solar shadows between parts, covered and facing faces and emission to space) follows the joint too. Thermal \
             internal view factors, enclosure radiation, conduction and the thermal image use the written pose. \
             The headline mass properties and RCS unloading apply the angle of a fixed joint and keep a tracking one at the written pose; the attitude analyses (slew time, reaction wheel \
             unloading frequency, disturbance torques) take the worst case over the range of a tracking joint, and interference and cone \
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
