//! 姿勢の解析が仮定する質量特性（関節の可動範囲の最悪値）。**姿勢の解析に渡す慣性と重心の範囲はここだけ**。
//!
//! 関節を持つ設計では、書かれた姿勢の値より、可動範囲の走査（[`super::joint_sweep`]）で得た値のほうが姿勢の解析にとって保守側になる。
//! 使う値は解析が計算する量ごとに決まる。
//!
//! | 解析の量 | 使う値 | 理由 |
//! |---|---|---|
//! | 姿勢変更（`aocs.slew_time`）の慣性 | 機体の x・y・z の軸ごとに、可動範囲での慣性テンソルの対角成分の最大 | 軸まわりの慣性 `êᵀ I ê` が大きいほど遅い（解析は機体の軸ごとに評価する） |
//! | 重力傾斜トルク | 主慣性モーメントの差（最大 − 最小）が最大になる標本の慣性テンソル | 重力傾斜トルクの大きさは主慣性モーメントの差に比例する |
//! | 空力・太陽輻射圧・推力誤差の腕 | 重心の包絡（軸ごとの最小・最大の箱）の頂点のうち、トルクが最大になる点 | トルクは腕に線形で、凸な関数の最大は頂点で出る |
//!
//! 関節が 2 つ以上あれば、同時に動かした組み合わせの最悪を取る（[`super::joint_combination`]）。
//! 可動の関節が無い設計の値は見出しのまま（固定の関節は、見出しが書かれた角度に置く）で、入力にもメモを足さない。
//! どの関節のどの角度の値を使ったかは [`AttitudeJointNotes`] が持ち、判定文（情報）は [`inertia_check`]・[`disturbance_checks`] が作る。

mod checks;

use super::MassPropertiesSummary;
use super::joint_combination::MassPropertiesCombination;
use super::joint_sweep::{MassPropertiesJointSweep, spread};
use crate::structure::external_geometry::BodyAxis;
use crate::structure::joint_range::JointAngle;
use sat_astro::math::{Mat3, Vec3};
use sat_units::typed::{Angle, Qty};
use serde::{Deserialize, Serialize};

pub use checks::{disturbance_checks, inertia_check};

/// 同じ値とみなす相対の幅。これより差が小さければ書かれた姿勢の値のままにする。
const SAME: f64 = 1e-9;

/// 関節の可動範囲での重心の包絡（機体座標系の箱）。書かれた姿勢の重心を含む。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CenterOfMassRange {
    /// 書かれた姿勢の重心 [m]
    pub written: Vec3,
    /// 軸ごとの最小 [m]
    pub min: Vec3,
    /// 軸ごとの最大 [m]
    pub max: Vec3,
}

impl CenterOfMassRange {
    /// 箱の 8 つの頂点 [m]。
    pub fn corners(&self) -> [Vec3; 8] {
        let pick = |hi: bool, lo: f64, up: f64| if hi { up } else { lo };
        std::array::from_fn(|i| {
            Vec3::new(
                pick(i & 1 != 0, self.min.x, self.max.x),
                pick(i & 2 != 0, self.min.y, self.max.y),
                pick(i & 4 != 0, self.min.z, self.max.z),
            )
        })
    }

    /// 重心の候補（書かれた姿勢、続けて箱の 8 つの頂点）。トルクは重心に線形なので、箱の中での最大は頂点で出る。
    pub fn candidates(&self) -> Vec<Vec3> {
        std::iter::once(self.written)
            .chain(self.corners())
            .collect()
    }

    /// 重心を頂点に置いたときの値 `f(重心)` のうち、大きさが最大のもの。`f` は重心に線形（トルク）なので、
    /// 箱の中での最大は頂点で出る。同じ大きさなら書かれた姿勢に近い先の頂点（頂点の並びの先頭）。
    pub fn worst_at_corners(&self, f: impl Fn(Vec3) -> Vec3) -> Vec3 {
        largest(self.candidates().into_iter().map(f))
    }
}

/// 値の列のうち大きさが最大のもの。同じ大きさ（相対 [`SAME`] 以内）なら先のもの。列が空なら 0。
pub fn largest(values: impl IntoIterator<Item = Vec3>) -> Vec3 {
    let mut it = values.into_iter();
    let Some(mut best) = it.next() else {
        return Vec3::ZERO;
    };
    for v in it {
        if v.norm() > best.norm() * (1.0 + SAME) {
            best = v;
        }
    }
    best
}

impl CenterOfMassRange {
    /// 力の向き `direction` に対する腕 `arm`（圧力中心 − 書かれた重心）を、重心が箱の中で動いたときに最もトルクが大きい腕に直す。
    /// 圧力中心は機体に固定なので、重心が頂点 `c` にあれば腕は `arm + (書かれた重心 − c)`。トルクの大きさは `|腕 × 向き|` で、
    /// 腕に線形なので最大は頂点（書かれた姿勢を含めて比べる）。
    pub fn worst_arm(&self, arm: Vec3, direction: Vec3) -> Vec3 {
        let mut best = arm;
        for c in self.corners() {
            let candidate = arm + (self.written - c);
            if candidate.cross(direction).norm() > best.cross(direction).norm() * (1.0 + SAME) {
                best = candidate;
            }
        }
        best
    }
}

/// 使った包絡の量。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum EnvelopeQuantity {
    /// 軸まわりの慣性モーメント（`axis` の軸。最大を使う）
    Inertia,
    /// 主慣性モーメントの差（最大を使う）
    PrincipalSpread,
    /// 重心の座標の最小（`axis` の軸）
    CentreOfMassMin,
    /// 重心の座標の最大（`axis` の軸）
    CentreOfMassMax,
}

/// 姿勢の解析が使った包絡の値 1 つ（どの関節の、どの角度の値か）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EnvelopeUse {
    /// 関節を持つ部品の ID
    pub joint: String,
    pub quantity: EnvelopeQuantity,
    /// 軸ごとの量（慣性・重心）の軸。主慣性モーメントの差は `None`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub axis: Option<BodyAxis>,
    /// その値が出た関節の角度 [rad]
    pub angle: Qty<Angle>,
    /// 同じ姿勢で、書かれた姿勢から動いているほかの関節（関節を組み合わせた値のとき）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<JointAngle>>"))]
    pub with: Vec<JointAngle>,
    /// 使った値（慣性・差は kg·m²、重心は m）
    pub worst: f64,
    /// 書かれた姿勢の値（同じ単位）
    pub written: f64,
}

/// 姿勢の解析が関節の可動範囲の値を使ったことの記録（入力に載せ、判定文は解析が [`inertia_check`] などで作る）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AttitudeJointNotes {
    /// 走査した関節の数
    pub swept_joints: u32,
    /// 関節を組み合わせて探したときの、組み合わせの格子の刻み（関節が 1 つなら無い）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub combined_step: Option<Qty<Angle>>,
    /// 書かれた姿勢の値と違う値を使った量
    pub uses: Vec<EnvelopeUse>,
}

impl AttitudeJointNotes {
    /// 記録が空（関節を走査していない）か。
    pub fn is_empty(&self) -> bool {
        self.swept_joints == 0 && self.uses.is_empty()
    }
}

/// 姿勢の解析に渡す質量特性（書かれた姿勢と、関節の可動範囲での最悪値）。
#[derive(Debug, Clone)]
pub struct AttitudeMassProperties {
    /// 姿勢変更に使う慣性テンソル（対角成分が可動範囲での軸ごとの最大。非対角は書かれた姿勢）[kg·m²]
    pub slew_inertia: Mat3,
    /// 重力傾斜トルクに使う慣性テンソル [kg·m²]
    pub gravity_gradient_inertia: Mat3,
    /// 重心の包絡（関節が無ければ `None`）
    pub center_of_mass: Option<CenterOfMassRange>,
    pub notes: AttitudeJointNotes,
}

fn component(v: Vec3, axis: BodyAxis) -> f64 {
    match axis {
        BodyAxis::X => v.x,
        BodyAxis::Y => v.y,
        BodyAxis::Z => v.z,
    }
}

fn differs(worst: f64, written: f64) -> bool {
    (worst - written).abs() > SAME * worst.abs().max(written.abs())
}

/// 書かれた姿勢の質量特性 `reference` と可動範囲の走査から、姿勢の解析が仮定する質量特性を求める。
/// 関節を組み合わせた結果 `combined` があれば（関節が 2 つ以上）それを使い、無ければ関節ごとの走査 `sweeps` を使う。
/// 走査が空（関節が無い）なら書かれた姿勢の値のまま。
pub fn attitude_mass_properties(
    reference: &MassPropertiesSummary,
    sweeps: &[MassPropertiesJointSweep],
    combined: Option<&MassPropertiesCombination>,
) -> AttitudeMassProperties {
    let mut out = AttitudeMassProperties {
        slew_inertia: reference.inertia,
        gravity_gradient_inertia: reference.inertia,
        center_of_mass: None,
        notes: AttitudeJointNotes::default(),
    };
    if sweeps.is_empty() {
        return out;
    }
    out.notes.swept_joints = sweeps.len() as u32;
    out.notes.combined_step = combined.map(|c| c.angle_step);
    let mut range = CenterOfMassRange {
        written: reference.center_of_mass,
        min: reference.center_of_mass,
        max: reference.center_of_mass,
    };
    for axis in BodyAxis::ALL {
        let inertia = match combined {
            Some(c) => combined_inertia(reference, c, axis),
            None => largest_inertia(reference, sweeps, axis),
        };
        if let Some(u) = inertia {
            set_diagonal(&mut out.slew_inertia, axis, u.worst);
            out.notes.uses.push(u);
        }
        for pick_min in [true, false] {
            let centre = match combined {
                Some(c) => combined_centre(reference.center_of_mass, c, axis, pick_min),
                None => extreme_centre(reference.center_of_mass, sweeps, axis, pick_min),
            };
            if let Some(u) = centre {
                set_component(
                    if pick_min {
                        &mut range.min
                    } else {
                        &mut range.max
                    },
                    axis,
                    u.worst,
                );
                out.notes.uses.push(u);
            }
        }
    }
    out.center_of_mass = Some(range);
    let spread = match combined {
        Some(c) => combined_spread(reference, c),
        None => widest_spread(reference, sweeps),
    };
    if let Some((u, tensor)) = spread {
        out.gravity_gradient_inertia = tensor;
        out.notes.uses.push(u);
    }
    out
}

fn set_component(v: &mut Vec3, axis: BodyAxis, value: f64) {
    match axis {
        BodyAxis::X => v.x = value,
        BodyAxis::Y => v.y = value,
        BodyAxis::Z => v.z = value,
    }
}

fn set_diagonal(m: &mut Mat3, axis: BodyAxis, value: f64) {
    let i = axis as usize;
    m.m[i][i] = value;
}

/// `axis` まわりの慣性の最大が最も大きい関節の使った値（書かれた姿勢と同じなら `None`）。
fn largest_inertia(
    reference: &MassPropertiesSummary,
    sweeps: &[MassPropertiesJointSweep],
    axis: BodyAxis,
) -> Option<EnvelopeUse> {
    let i = axis as usize;
    let written = reference.inertia.m[i][i];
    let value = |s: &MassPropertiesJointSweep| component(s.inertia_diagonal.max, axis);
    let s = sweeps
        .iter()
        .max_by(|a, b| value(a).total_cmp(&value(b)))
        .filter(|s| differs(value(s), written))?;
    Some(EnvelopeUse {
        joint: s.id.clone(),
        quantity: EnvelopeQuantity::Inertia,
        axis: Some(axis),
        angle: Qty::from_raw(component(s.inertia_diagonal.max_angle, axis)),
        with: Vec::new(),
        worst: value(s),
        written,
    })
}

/// `axis` の重心の座標の最小（`pick_min`）か最大の、書かれた姿勢より外へ最も広がる関節の使った値（広がらなければ `None`）。
fn extreme_centre(
    written: Vec3,
    sweeps: &[MassPropertiesJointSweep],
    axis: BodyAxis,
    pick_min: bool,
) -> Option<EnvelopeUse> {
    let sign = if pick_min { -1.0 } else { 1.0 };
    let value = |s: &MassPropertiesJointSweep| {
        let e = &s.center_of_mass;
        component(if pick_min { e.min } else { e.max }, axis)
    };
    let base = component(written, axis);
    let s = sweeps
        .iter()
        .max_by(|a, b| (sign * value(a)).total_cmp(&(sign * value(b))))
        .filter(|s| differs(value(s), base) && sign * value(s) > sign * base)?;
    let e = &s.center_of_mass;
    Some(EnvelopeUse {
        joint: s.id.clone(),
        quantity: if pick_min {
            EnvelopeQuantity::CentreOfMassMin
        } else {
            EnvelopeQuantity::CentreOfMassMax
        },
        axis: Some(axis),
        angle: Qty::from_raw(component(
            if pick_min { e.min_angle } else { e.max_angle },
            axis,
        )),
        with: Vec::new(),
        worst: value(s),
        written: base,
    })
}

/// 主慣性モーメントの差が最も大きい関節の使った値と、その標本の慣性テンソル（書かれた姿勢より大きくならなければ `None`）。
fn widest_spread(
    reference: &MassPropertiesSummary,
    sweeps: &[MassPropertiesJointSweep],
) -> Option<(EnvelopeUse, Mat3)> {
    let written = spread(reference.principal_moments);
    let s = sweeps.iter().max_by(|a, b| {
        a.largest_principal_spread
            .spread
            .value()
            .total_cmp(&b.largest_principal_spread.spread.value())
    })?;
    let w = &s.largest_principal_spread;
    let worst = w.spread.value();
    (differs(worst, written) && worst > written).then(|| {
        (
            EnvelopeUse {
                joint: s.id.clone(),
                quantity: EnvelopeQuantity::PrincipalSpread,
                axis: None,
                angle: w.angle,
                with: Vec::new(),
                worst,
                written,
            },
            w.inertia,
        )
    })
}

/// 組み合わせで見つけた値の記録。値が書かれた姿勢と違うなら、角度が 0 でない関節が少なくとも 1 つある
/// （どれも 0 なら書かれた姿勢そのものなので `None`）。
fn combined_use(
    c: &MassPropertiesCombination,
    angles: &[Qty<Angle>],
    (quantity, axis): (EnvelopeQuantity, Option<BodyAxis>),
    (worst, written): (f64, f64),
) -> Option<EnvelopeUse> {
    let mut turned = c
        .joints
        .iter()
        .zip(angles)
        .filter(|(_, a)| a.value() != 0.0)
        .map(|(j, a)| JointAngle {
            joint: j.clone(),
            angle: *a,
        });
    let first = turned.next()?;
    Some(EnvelopeUse {
        joint: first.joint,
        quantity,
        axis,
        angle: first.angle,
        with: turned.collect(),
        worst,
        written,
    })
}

/// [`largest_inertia`] の、関節を組み合わせたもの。
fn combined_inertia(
    reference: &MassPropertiesSummary,
    c: &MassPropertiesCombination,
    axis: BodyAxis,
) -> Option<EnvelopeUse> {
    let i = axis as usize;
    let written = reference.inertia.m[i][i];
    let worst = component(c.inertia_diagonal.max, axis);
    differs(worst, written)
        .then(|| {
            combined_use(
                c,
                &c.inertia_diagonal.max_angles[i],
                (EnvelopeQuantity::Inertia, Some(axis)),
                (worst, written),
            )
        })
        .flatten()
}

/// [`extreme_centre`] の、関節を組み合わせたもの。
fn combined_centre(
    written: Vec3,
    c: &MassPropertiesCombination,
    axis: BodyAxis,
    pick_min: bool,
) -> Option<EnvelopeUse> {
    let range = &c.center_of_mass;
    let (value, angles, quantity) = if pick_min {
        (
            range.min,
            &range.min_angles,
            EnvelopeQuantity::CentreOfMassMin,
        )
    } else {
        (
            range.max,
            &range.max_angles,
            EnvelopeQuantity::CentreOfMassMax,
        )
    };
    let (worst, written) = (component(value, axis), component(written, axis));
    differs(worst, written)
        .then(|| {
            combined_use(
                c,
                &angles[axis as usize],
                (quantity, Some(axis)),
                (worst, written),
            )
        })
        .flatten()
}

/// [`widest_spread`] の、関節を組み合わせたもの。
fn combined_spread(
    reference: &MassPropertiesSummary,
    c: &MassPropertiesCombination,
) -> Option<(EnvelopeUse, Mat3)> {
    let written = spread(reference.principal_moments);
    let s = &c.largest_principal_spread;
    let worst = s.spread.value();
    if !differs(worst, written) {
        return None;
    }
    let kind = (EnvelopeQuantity::PrincipalSpread, None);
    Some((
        combined_use(c, &s.angles, kind, (worst, written))?,
        s.inertia,
    ))
}

#[cfg(test)]
mod tests;
