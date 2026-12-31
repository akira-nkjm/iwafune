//! 関節の可動範囲の走査に共通の部分（質量特性・干渉・円錐の遮りが共有する）。
//!
//! **走査する角度の格子と、範囲の規則はここだけ**: 刻みの上限 [`MAX_STEP`]（5°）、範囲の両端を含む等間隔の格子 [`grid`]、
//! 範囲が無い関節は全周（−180° から 180°）の既定 [`travel`]。質量特性の走査（`mass_properties::joint_sweep`）と、
//! 干渉・円錐の遮りの走査（[`SweptJoint`]）は同じ格子を使う。箱や円錐を関節の角度へ動かす計算は
//! `sat_astro::math::joint::RigidMotion` だけ（[`SweptJoint::motion`]）で、ここに第二の回転の計算は置かない。
//!
//! # 刻みと見落としの上限
//!
//! 角度の刻みを `h` とすると、格子にない角度から最も近いサンプルまでは `h/2` 以内。関節の軸から距離 `R` にある点は、
//! `Δθ` だけ回ると弦の長さ `2R·sin(Δθ/2)` 動くので、動かす物のどの点も、真の角度と最も近いサンプルの間で
//! **高々 [`miss_margin`] = `2R·sin(h/4)`** しかずれない（隣り合うサンプルの間では `2R·sin(h/2)`）。したがって、
//! 許容差とこの余裕を足した値より深い重なりは、最も近いサンプルでも幾何の許容差を超える。
//! 干渉ではサンプルで縁の接触に分類されると報告されないため、この余裕は干渉の検出を保証しない。

use crate::spec::{AnalysisError, quantity_text};
use sat_astro::math::Vec3;
use sat_astro::math::joint::RigidMotion;
use sat_units::typed::{Angle, Length, Qty};
use serde::{Deserialize, Serialize};

/// 走査の刻みの上限 [rad]（5°）。範囲をこれ以下の等間隔に割る。
pub const MAX_STEP: f64 = 5.0 * std::f64::consts::PI / 180.0;

/// 可動範囲の幅の上限 [rad]（4 周 = 8π）。回転の関節で 1 周を超える範囲は書かれた姿勢の繰り返しにすぎず、数周を超える範囲は
/// 単位の取り違え（deg を rad と書くなど）でしか起きない。モデルの検査（`fune_model::check::JOINT_RANGE_MAX_WIDTH_RAD`）と同じ値
/// （projection のテストが一致を確かめる）。
pub const MAX_TRAVEL: f64 = 8.0 * std::f64::consts::PI;

/// 格子の区間の数の上限（10 万 = 角度の配列が約 0.8 MB）。範囲の幅の上限（[`travel`]）を通った範囲は、刻み [`MAX_STEP`] なら
/// 288 区間まで、検証に使う 0.05° の細かい刻みでも 4 周で 28 800 区間なので、通常の使い方は届かない。
/// 幅の検査を通らない呼び出しが、大きな配列を確保しないための最後の砦。
pub const MAX_INTERVALS: f64 = 100_000.0;

/// 関節の角度を組み合わせるときの、直積の数の上限（質量特性では全体、干渉と円錐の遮りでは組ごと）。
/// 全周の関節 2 つを 5° 刻みで組み合わせた数（73² = 5329）は収まる。
pub const MAX_COMBINATIONS: usize = 20_000;

/// 長さ `len` の列を `stride` 個おきに間引いた添字（両端を含む）。
pub fn thinned(len: usize, stride: usize) -> Vec<usize> {
    let last = len.saturating_sub(1);
    let mut out: Vec<usize> = (0..last).step_by(stride).collect();
    out.push(last);
    out
}

/// 長さ `lens` の列の直積が `limit` に収まる、いちばん細かい間引き（1 なら間引かない）。関節が多く、両端だけでも超えるなら `None`。
pub fn thinning(lens: &[usize], limit: usize) -> Option<usize> {
    let longest = lens.iter().copied().max().unwrap_or(1).max(2);
    (1..longest).find(|&stride| {
        lens.iter()
            .try_fold(1_usize, |n, len| n.checked_mul(thinned(*len, stride).len()))
            .is_some_and(|count| count <= limit)
    })
}

/// 組み合わせの格子の刻み `step` [rad] が、関節 1 つの走査より粗いか。
pub fn is_coarsened(step: f64) -> bool {
    step > MAX_STEP * (1.0 + 1e-9)
}

/// 組み合わせの格子の刻みの文（組み合わせを探す解析の判定文が共有する）。
pub fn combination_step_text(step: f64) -> String {
    let text = quantity_text::<Angle>(step);
    if is_coarsened(step) {
        format!(
            "The combinations are sampled every {text}, coarser than the step of one joint to limit their number, and each extreme is then refined one joint at a time at the finer step; an extreme between the samples can be missed"
        )
    } else {
        format!("The combinations are sampled every {text}, the step used for one joint")
    }
}

/// 関節 1 つの角度。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointAngle {
    /// 関節を持つ部品の ID
    pub joint: String,
    pub angle: Qty<Angle>,
}

/// 走査する角度（範囲を `max_step` 以下の等間隔に割った両端を含む列）と、実際の刻み。区間の数が [`MAX_INTERVALS`] を超えるなら、
/// 確保する前に入力の誤り（切り詰めない。両端を含むことと刻みの上限の約束を守れないため）。
pub fn grid(id: &str, lo: f64, hi: f64, max_step: f64) -> Result<(Vec<f64>, f64), AnalysisError> {
    let n = ((hi - lo) / max_step - 1e-9).ceil().max(1.0);
    if n.is_nan() || n > MAX_INTERVALS {
        return Err(AnalysisError::InvalidInput(format!(
            "Joint {id}: the range needs more than {MAX_INTERVALS} sample intervals at the {:.3} deg step limit",
            max_step.to_degrees()
        )));
    }
    let step = (hi - lo) / n;
    let angles = (0..=n as u32).map(|i| lo + step * f64::from(i)).collect();
    Ok((angles, step))
}

/// 関節の可動範囲 [min, max] [rad]。範囲が無ければ全周（−180° から 180°）。有限で `min < max` で、幅が [`MAX_TRAVEL`]（4 周）
/// 以下でなければ入力の誤り。
pub fn travel(id: &str, range: Option<[Qty<Angle>; 2]>) -> Result<[f64; 2], AnalysisError> {
    let [lo, hi] = range.map_or([-std::f64::consts::PI, std::f64::consts::PI], |r| {
        r.map(|a| a.value())
    });
    if !(lo.is_finite() && hi.is_finite() && hi > lo) {
        return Err(AnalysisError::InvalidInput(format!(
            "Joint {id}: the range must be finite with min below max"
        )));
    }
    if hi - lo > MAX_TRAVEL {
        return Err(AnalysisError::InvalidInput(format!(
            "Joint {id}: the range is wider than four turns, which is not a joint travel (check the angle unit)"
        )));
    }
    Ok([lo, hi])
}

/// 動かす物の見落としの上限 [m]: 軸から `reach` の距離にある点が、サンプルの刻み `step` [rad] の格子で、真の角度と最も近い
/// サンプルの間に動く弦の長さ `2R·sin(h/4)`。
pub fn miss_margin(reach: f64, step: f64) -> f64 {
    2.0 * reach * (step / 4.0).sin()
}

/// 角度の区間 [from, to]（連続して該当したサンプルの両端の角度）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointAngleInterval {
    pub from_angle: Qty<Angle>,
    pub to_angle: Qty<Angle>,
}

/// 続くサンプルの真偽（`hit`）から、真の区間（両端のサンプルを含む）を作る。
pub fn intervals(angles: &[f64], hit: &[bool]) -> Vec<JointAngleInterval> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for i in 0..=angles.len() {
        let on = i < angles.len() && hit.get(i).copied().unwrap_or(false);
        match (on, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push(JointAngleInterval {
                    from_angle: Qty::from_raw(angles[s]),
                    to_angle: Qty::from_raw(angles[i - 1]),
                });
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// 干渉・円錐の遮りで走査する関節 1 つ（機体座標系。書かれた姿勢での値）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SweptJoint {
    /// 関節を持つ部品の ID
    pub id: String,
    /// 回転の軸（機体座標系。単位ベクトル）
    pub axis: Vec3,
    /// 回転の中心（関節を持つ部品の原点。機体座標系）[m]
    pub pivot: Vec3,
    /// 可動範囲 [min, max] [rad]（角度 0 が書かれた姿勢）。省略は全周
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<[Qty<Angle>; 2]>"))]
    pub range: Option<[Qty<Angle>; 2]>,
    /// 固定の関節（`fixed`）の角度 [rad]。あれば範囲は走査せず、この角度の 1 つだけを見る
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub fixed_angle: Option<Qty<Angle>>,
    /// この関節が動かす部品の ID（関節を持つ部品とその取付の子孫。箱を持たない部品も含んでよい）
    pub moves: Vec<String>,
}

/// 走査する角度の列と刻み。
pub struct Samples {
    pub angles: Vec<f64>,
    /// 刻み [rad]（固定の関節は 0）
    pub step: f64,
    pub travel: [f64; 2],
}

impl SweptJoint {
    /// 走査する角度。固定の関節は書かれた角度の 1 つだけで、角度が 0 なら書かれた姿勢と同じなので `None`（走査しない）。
    pub fn samples(&self) -> Result<Option<Samples>, AnalysisError> {
        if let Some(angle) = self.fixed_angle {
            let a = angle.value();
            if !a.is_finite() {
                return Err(AnalysisError::InvalidInput(format!(
                    "Joint {}: the angle must be finite",
                    self.id
                )));
            }
            return Ok((a != 0.0).then(|| Samples {
                angles: vec![a],
                step: 0.0,
                travel: [a, a],
            }));
        }
        let [lo, hi] = travel(&self.id, self.range)?;
        let (angles, step) = grid(&self.id, lo, hi, MAX_STEP)?;
        Ok(Some(Samples {
            angles,
            step,
            travel: [lo, hi],
        }))
    }

    /// 角度 `angle` での運動（軸まわり、支点を通る。`RigidMotion` だけが回す）。
    pub fn motion(&self, angle: f64) -> RigidMotion {
        RigidMotion::about(self.axis, angle, self.pivot)
    }

    /// 部品 `id` をこの関節が動かすか。
    pub fn moves_part(&self, id: &str) -> bool {
        self.moves.iter().any(|m| m == id)
    }

    /// 動かす物を包む球（中心・半径）から、軸までの最大の距離 `R`（軸は支点を通る。球は軸の距離 + 半径で押さえる）。
    pub fn reach(&self, spheres: &[(Vec3, f64)]) -> f64 {
        spheres
            .iter()
            .map(|&(c, r)| {
                let v = c - self.pivot;
                (v - self.axis.scale(v.dot(self.axis))).norm() + r
            })
            .fold(0.0, f64::max)
    }
}

/// 動く球が支点のまわりに回って通る領域と、動かない球が、離れているか（通る領域は支点を中心にした球で押さえる）。
/// 真なら、どの角度でも交わらない。
pub fn orbit_disjoint(moving: (Vec3, f64), pivot: Vec3, fixed: (Vec3, f64)) -> bool {
    (fixed.0 - pivot).norm() > (moving.0 - pivot).norm() + moving.1 + fixed.1
}

/// 値が不正で走査できなかった関節（出力に残す。その関節の可動範囲は確かめていない）。
/// 注意の文だけでなく構造で残すので、終了コードや要約の文に頼らず、走査を終えたかどうかを機械が読める。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UnsweptJoint {
    pub id: String,
    /// 走査できなかった理由（英文）
    pub reason: String,
}

/// 関節 1 つの走査の概要（出力に残す）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointRangeSweep {
    pub id: String,
    /// 走査した範囲の下端・上端（固定の関節は同じ角度）
    pub travel_min: Qty<Angle>,
    pub travel_max: Qty<Angle>,
    /// サンプルの数（両端を含む）
    pub samples: u32,
    /// サンプルの刻み（固定の関節は 0）
    pub angle_step: Qty<Angle>,
    /// 比べた組（円錐なら円錐と箱の組）の数（動く物と動かない物の組。どちらも動くものは相対が変わらないので数えない）
    pub items_swept: u32,
    /// 動かした物の、軸からの最大の距離 `R`（球で押さえた値）
    pub reach: Qty<Length>,
    /// 最も近いサンプルからの幾何の変位の上限 `2R·sin(h/4)`。干渉で縁の接触と判定される場合は、検出を保証しない
    pub miss_margin: Qty<Length>,
}

impl JointRangeSweep {
    pub fn new(joint: &SweptJoint, s: &Samples, items: usize, reach: f64) -> Self {
        Self {
            id: joint.id.clone(),
            travel_min: Qty::from_raw(s.travel[0]),
            travel_max: Qty::from_raw(s.travel[1]),
            samples: u32::try_from(s.angles.len()).unwrap_or(u32::MAX),
            angle_step: Qty::from_raw(s.step),
            items_swept: u32::try_from(items).unwrap_or(u32::MAX),
            reach: Qty::from_raw(reach),
            miss_margin: Qty::from_raw(miss_margin(reach, s.step)),
        }
    }
}

#[cfg(test)]
mod tests;
