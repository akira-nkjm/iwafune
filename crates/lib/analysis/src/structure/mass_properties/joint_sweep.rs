//! 関節の可動範囲にわたる質量特性（`structure.mass_properties` と `propulsion.mass_properties` が共有する）。
//!
//! 質量特性の見出しは書かれた姿勢（関節の角度 0）の値で、ここはそれに加えて、関節ごとに可動範囲を一定の刻みで走査し、
//! 重心・慣性テンソルの対角成分・主慣性モーメントの最小と最大、およびそれが出る角度を返す。関節に動かされる部品
//! （[`MassPropertiesItem::moved_by`]。関節を持つ部品とその取付の子孫）を、関節の軸まわりに部品の原点（回転の中心）を通して
//! 剛体として回す。**回転は `Quat::from_axis_angle` だけ**（関節の数学は `sat_astro::math::joint` と同じ向き: 右手系）。
//!
//! # 刻みと誤差の上限
//!
//! 刻みは [`MAX_STEP`]（5°）以下の等間隔（範囲の両端を含む。全周は 73 サンプル）。重心の座標は θ の、慣性テンソルの成分は θ の
//! 2 次までの三角多項式（定数 + cosθ, sinθ, cos2θ, sin2θ）なので、極値の場所から最も近いサンプルまでは h/2 以内で、
//! ベルンシュタインの不等式 ‖T″‖ ≤ n²‖T‖ から、サンプルの最大が真の最大より小さい量は高々 `n²·A·h²/8`
//! （`A` は全周での半幅、重心は n = 1、成分は n = 2）。主慣性モーメントは固有値で、ワイルの不等式から θ について
//! `‖I′‖₂` を傾きとするリプシッツ連続（交差で折れるので 2 階微分では抑えられない）、`‖I′‖₂ ≤ 2·max‖I − I₀‖₂`
//! なので誤差は高々 `max‖I − I₀‖₂·h`。テスト（`tests.rs`）は、粗いサンプルと十分細かいサンプルの差がこの上限の中にあることを確かめる。
//!
//! # 複数の関節
//!
//! 関節は 1 つずつ、ほかの関節を書かれた姿勢（角度 0）に置いて走査する。組み合わせた極値は探さない
//! （連鎖した関節は回転の中心と軸が前の関節で動くので、全格子は取付の連鎖の合成が要る）。出力の判定文がそう述べる。

use super::{MassPropertiesItem, mass_properties};
use crate::spec::{AnalysisError, Check, Verdict, quantity_text};
use sat_astro::math::joint::RigidMotion;
use sat_astro::math::{Mat3, Quat, Vec3};
use sat_units::typed::{Angle, Fraction, Length, MomentOfInertia, Qty};
use serde::{Deserialize, Serialize};

/// 走査の刻みの上限 [rad]（5°）。範囲をこれ以下の等間隔に割る。
pub const MAX_STEP: f64 = 5.0 * std::f64::consts::PI / 180.0;

/// 可動範囲を走査する関節 1 つ（機体座標系。書かれた姿勢での値）。固定の関節（`fixed`）は含めない。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MassPropertiesJoint {
    /// 関節を持つ部品の ID（[`MassPropertiesItem::moved_by`] が指す）
    pub id: String,
    /// 回転の軸（機体座標系。単位ベクトル）
    pub axis: Vec3,
    /// 回転の中心（関節を持つ部品の原点。機体座標系）[m]
    pub pivot: Vec3,
    /// 可動範囲 [min, max] [rad]（角度 0 が書かれた姿勢）。省略は全周（−180° から 180°）
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<[Qty<Angle>; 2]>"))]
    pub range: Option<[Qty<Angle>; 2]>,
}

/// 1 つの量（3 成分）の走査での最小・最大と、それが出た角度。成分の並びは量による（重心は x, y, z、
/// 慣性の対角は Ixx, Iyy, Izz、主慣性モーメントは昇順の 3 つ）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MassPropertiesEnvelope {
    pub min: Vec3,
    pub max: Vec3,
    /// 成分ごとの最小が出た関節の角度 [rad]（刻みの分解能。同じ値なら書かれた姿勢の 0）
    pub min_angle: Vec3,
    /// 成分ごとの最大が出た関節の角度 [rad]
    pub max_angle: Vec3,
}

/// 関節 1 つの走査の結果。範囲には書かれた姿勢（角度 0）の値も入っている。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MassPropertiesJointSweep {
    pub id: String,
    /// 走査した範囲の下端・上端
    pub travel_min: Qty<Angle>,
    pub travel_max: Qty<Angle>,
    /// サンプルの数（両端を含む。書かれた姿勢は別に入れる）
    pub samples: u32,
    /// サンプルの刻み（等間隔）
    pub angle_step: Qty<Angle>,
    /// 重心（機体座標系）[m]
    pub center_of_mass: MassPropertiesEnvelope,
    /// 重心まわりの慣性テンソルの対角成分（機体座標系）[kg·m²]
    pub inertia_diagonal: MassPropertiesEnvelope,
    /// 主慣性モーメント（昇順に並べた k 番目どうし）[kg·m²]
    pub principal_moments: MassPropertiesEnvelope,
    /// 書かれた姿勢の主慣性モーメントに対する変化（最大 − 最小）の比の、3 つのうち最大
    pub principal_change: Fraction,
    /// 主慣性モーメントの差（最大 − 最小）が最大になる標本（重力傾斜トルクは差に比例する。姿勢の解析の保守側の値）
    pub largest_principal_spread: MassPropertiesSpread,
}

/// 主慣性モーメントの差（最大 − 最小）が最も大きい標本。書かれた姿勢（角度 0）も候補で、同じ値なら書かれた姿勢のまま。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MassPropertiesSpread {
    /// 最大の主慣性モーメント − 最小の主慣性モーメント
    pub spread: Qty<MomentOfInertia>,
    /// その標本の関節の角度 [rad]
    pub angle: Qty<Angle>,
    /// その標本の重心まわりの慣性テンソル（機体座標系）[kg·m²]
    pub inertia: Mat3,
}

/// 走査の途中の最小・最大。
struct Track {
    env: MassPropertiesEnvelope,
}

/// 同じ値とみなす相対の幅。理論上は一定の量（回転軸まわりの慣性など）が行列の積の丸め（約 1e-16）でわずかに
/// 動いても、極値の角度が乱れないようにする。
const TIE: f64 = 1e-12;

impl Track {
    fn new(v: Vec3) -> Self {
        Self {
            env: MassPropertiesEnvelope {
                min: v,
                max: v,
                min_angle: Vec3::ZERO,
                max_angle: Vec3::ZERO,
            },
        }
    }

    fn update(&mut self, v: Vec3, angle: f64) {
        let e = &mut self.env;
        let pairs = [
            (
                v.x,
                &mut e.min.x,
                &mut e.max.x,
                &mut e.min_angle.x,
                &mut e.max_angle.x,
            ),
            (
                v.y,
                &mut e.min.y,
                &mut e.max.y,
                &mut e.min_angle.y,
                &mut e.max_angle.y,
            ),
            (
                v.z,
                &mut e.min.z,
                &mut e.max.z,
                &mut e.min_angle.z,
                &mut e.max_angle.z,
            ),
        ];
        for (x, lo, hi, lo_at, hi_at) in pairs {
            let eps = TIE * (x.abs() + lo.abs().max(hi.abs()));
            if x < *lo - eps {
                (*lo, *lo_at) = (x, angle);
            }
            if x > *hi + eps {
                (*hi, *hi_at) = (x, angle);
            }
        }
    }
}

fn diagonal(m: &Mat3) -> Vec3 {
    Vec3::new(m.m[0][0], m.m[1][1], m.m[2][2])
}

/// 主慣性モーメント（昇順）の最大 − 最小。
pub fn spread(principal: Vec3) -> f64 {
    principal.z - principal.x
}

/// 部品を、関節の軸まわりに中心を通して `angle` だけ回す（`moved_by` に `joint.id` を持つ部品だけ）。
fn rotated(
    items: &[MassPropertiesItem],
    joint: &MassPropertiesJoint,
    angle: f64,
) -> Vec<MassPropertiesItem> {
    let motion = RigidMotion::about(joint.axis, angle, joint.pivot);
    items
        .iter()
        .map(|it| {
            let mut it = it.clone();
            if it.moved_by.contains(&joint.id) {
                let (position, orientation) =
                    motion.pose(it.position, it.orientation.unwrap_or(Quat::IDENTITY));
                it.position = position;
                it.orientation = Some(orientation);
            }
            it
        })
        .collect()
}

/// 走査する角度（範囲を `max_step` 以下の等間隔に割った両端を含む列）と、実際の刻み。
fn grid(lo: f64, hi: f64, max_step: f64) -> (Vec<f64>, f64) {
    let n = ((hi - lo) / max_step - 1e-9).ceil().max(1.0);
    let step = (hi - lo) / n;
    let angles = (0..=n as u32).map(|i| lo + step * f64::from(i)).collect();
    (angles, step)
}

/// 関節ごとの走査。動かす部品を持たない関節は返さない。見出しの質量特性（書かれた姿勢）は `items` から求める。
pub fn joint_sweeps(
    items: &[MassPropertiesItem],
    joints: &[MassPropertiesJoint],
) -> Result<Vec<MassPropertiesJointSweep>, AnalysisError> {
    let mut out = Vec::new();
    for joint in joints {
        if !items.iter().any(|it| it.moved_by.contains(&joint.id)) {
            continue;
        }
        let [lo, hi] = joint
            .range
            .map_or([-std::f64::consts::PI, std::f64::consts::PI], |r| {
                r.map(|a| a.value())
            });
        if !(lo.is_finite() && hi.is_finite() && hi > lo) {
            return Err(AnalysisError::InvalidInput(format!(
                "Joint {}: the range must be finite with min below max",
                joint.id
            )));
        }
        out.push(sweep_one(items, joint, [lo, hi], MAX_STEP)?);
    }
    Ok(out)
}

fn sweep_one(
    items: &[MassPropertiesItem],
    joint: &MassPropertiesJoint,
    [lo, hi]: [f64; 2],
    max_step: f64,
) -> Result<MassPropertiesJointSweep, AnalysisError> {
    let reference = mass_properties(items)?;
    let mut com = Track::new(reference.center_of_mass);
    let mut diag = Track::new(diagonal(&reference.inertia));
    let mut principal = Track::new(reference.principal_moments);
    let (angles, step) = grid(lo, hi, max_step);
    let mut widest = (spread(reference.principal_moments), 0.0, reference.inertia);
    for &angle in &angles {
        let s = mass_properties(&rotated(items, joint, angle))?;
        com.update(s.center_of_mass, angle);
        diag.update(diagonal(&s.inertia), angle);
        principal.update(s.principal_moments, angle);
        let d = spread(s.principal_moments);
        if d > widest.0 + TIE * (d.abs() + widest.0.abs()) {
            widest = (d, angle, s.inertia);
        }
    }
    let (p, r) = (&principal.env, reference.principal_moments);
    let change = [
        (p.max.x - p.min.x, r.x),
        (p.max.y - p.min.y, r.y),
        (p.max.z - p.min.z, r.z),
    ]
    .into_iter()
    .filter(|(_, base)| *base > 0.0)
    .map(|(d, base)| d / base)
    .fold(0.0, f64::max);
    Ok(MassPropertiesJointSweep {
        id: joint.id.clone(),
        travel_min: Qty::from_raw(lo),
        travel_max: Qty::from_raw(hi),
        samples: angles.len() as u32,
        angle_step: Qty::from_raw(step),
        center_of_mass: com.env,
        inertia_diagonal: diag.env,
        principal_moments: principal.env,
        principal_change: Fraction::new(change),
        largest_principal_spread: MassPropertiesSpread {
            spread: Qty::from_raw(widest.0),
            angle: Qty::from_raw(widest.1),
            inertia: widest.2,
        },
    })
}

/// 走査の判定文（関節ごとに 1 行。複数あれば組み合わせを探していない注意を 1 行足す）。`state` は推進系の状態名（積んだ・使った後）。
pub fn sweep_checks(sweeps: &[MassPropertiesJointSweep], state: Option<&str>) -> Vec<Check> {
    let (suffix, label) = state.map_or((String::new(), String::new()), |s| {
        (format!("_{s}"), format!(" ({s})"))
    });
    let mut out: Vec<Check> = sweeps
        .iter()
        .map(|s| {
            let com = &s.center_of_mass;
            let reach = (com.max - com.min).x.max((com.max - com.min).y).max((com.max - com.min).z);
            Check::new(
                &format!("joint_envelope{suffix}"),
                &format!("Mass properties over the joint range{label}"),
                Verdict::Ok,
                format!(
                    "Joint `{}` swept from {} to {} in {} samples (step {}): the principal moments change by up to {} of their written-pose values, the centre of mass by up to {} in one coordinate",
                    s.id,
                    quantity_text::<Angle>(s.travel_min.value()),
                    quantity_text::<Angle>(s.travel_max.value()),
                    s.samples,
                    quantity_text::<Angle>(s.angle_step.value()),
                    quantity_text::<Fraction>(s.principal_change.value()),
                    quantity_text::<Length>(reach),
                ),
            )
        })
        .collect();
    if sweeps.len() > 1 {
        out.push(Check::new(
            &format!("joint_envelope_combined{suffix}"),
            &format!("Joints swept one at a time{label}"),
            Verdict::Ok,
            "Each joint is swept alone with the other joints at the written pose; the combined extremes of several joints are not searched",
        ));
    }
    out
}

#[cfg(test)]
mod tests;
