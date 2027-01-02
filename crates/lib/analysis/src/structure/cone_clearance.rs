//! 円錐の遮りの確認（`structure.cone_clearance`）。スラスタの噴流と、センサの視野と、アンテナのビームを、**同じ 1 つの判定**で見る。
//! どちらも「ある点から、ある向きに、ある半頂角で広がる円錐」で、その中に機体の部品の箱が入っていないかを調べる。
//! 円錐を持つもの（担い手。[`ConeCarrier`]）の種類は [`ConeKind`] で区別するだけで、判定・規則・出力は共通。
//! 担い手の属性の対応（どの属性が軸・半頂角か、軸の符号、ビーム幅から半頂角への換算）は射影の表にだけある（担い手を増やすのは表の 1 行）。
//!
//! **噴流や視野を遮る部品が見つかっても警告で、エラーにも解析の失敗にもしない。** 箱は実際の形より大きいので、
//! 箱が円錐に入っても実物は入らないことがある。判定の文にも箱での近似であることを書く（干渉の確認 `structure.interference` と同じ立場）。
//! 噴流が当たった面への影響（熱・力・汚染）と、天体が視野に入る時間（`aocs.sensor_fov`）は、この解析の範囲外。
//!
//! 規則（モデル化の既定はここに持つ。入力は `Option`）:
//! - **頂点**: 担い手が頂点を持てばその点（箱の内側でも外側でも、書かれたまま）。無ければ、担い手の軸が担い手自身の箱から出る点
//!   （[`own_box_exit`]。箱を持たなければ、部品の原点）で、噴射口や受光面は、箱の軸に向いた面にあるとみなす。3D の表示も同じ関数を使う。
//! - **1 部品に円錐が複数あるとき**（ノズルごとの噴流）: 円錐ごとに判定して `cones` に並べ、`nozzle` で見分ける。
//!   検査のキーと承知は（担い手, 部品）の組のままで、2 本のノズルが同じ部品に当たれば 1 件にまとめて文に両方を書く。
//! - **担い手自身の箱は判定しない。取付の連鎖の上にある部品（担い手の取付先の祖先と、担い手を取付先とする子孫）も判定しない**:
//!   スラスタやセンサは取付先の箱の面に付くのが普通で、フレームやパネルの箱は担い手を含むので、いつも円錐に入ってしまう。
//!   兄弟・別の枝の部品（展開したパドルを含む）は、いつも判定する。
//!   例外は、頂点を書いた担い手の祖先で、その箱が頂点を含まないとき（[`mount::skips`]）。頂点が箱の外にあると書かれているので、
//!   その箱も円錐を遮りうるものとして判定する。限界: 頂点を書いていない担い手は、自分の取付先の中へ向いていても見えない。
//! - **距離の上限**: 頂点からの距離がこれ以下の点だけを見る。入力が無ければ、機体の大きさから決める
//!   （全部品の箱、担い手の位置、書かれた頂点に、関節が動かす物が支点のまわりに届く球を加えて含む軸平行な箱の対角線。書かれた姿勢でも
//!   関節のどの角度でも、機体の中の 2 点の距離はこれを超えないので、既定では何も除かない。書いた上限は関節の走査にも同じに効く）。
//! - **半頂角が無い担い手は判定せず、一覧に残す**（噴流の半頂角は任意の属性なので、何も仮定しない）。軸が無い・値が不正なものも同じ。
//! - 寸法が無い（または正でない）部品は判定せず、一覧に残す（箱の選び方は干渉の確認と共通）。
//!
//! - **承知済みの（担い手, 部品）**: 設計者が理由つきで承知した組は、円錐に入る部品として出力に残す（`acknowledged: true` と理由）が、
//!   判定は警告にしない（`ok`。規則は [`super::acknowledged`]。担い手が先、部品が後の順のある組）。
//!
//! 幾何は [`cone`]（円錐と向きつきの箱の厳密な交差）。箱は干渉の確認と同じ `OrientedBox`・`InterferenceBox`。

mod checks;
mod combined;
pub mod cone;
mod mount;
pub mod range_report;
mod swept;

use super::acknowledged::{Acknowledgement, find};
use super::interference::obb::OrientedBox;
use super::interference::{InterferenceBox, InterferenceSkipped, count, usable_boxes};
use crate::spec::{
    Analysis, AnalysisArea, AnalysisError, AnalysisKind, Check, System, ensure_non_negative,
};
use crate::structure::joint_pairs::{JointPairCombination, reach_of};
use crate::structure::joint_range::{JointRangeSweep, SweptJoint, UnsweptJoint};
use checks::checks;
use cone::{Cone, contact};
use range_report::{ConeRangeObstruction, merge};
use sat_astro::math::Vec3;
use sat_units::typed::{Angle, Length, Qty};
use serde::{Deserialize, Serialize};
use std::f64::consts::FRAC_PI_2;

/// 円錐の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ConeKind {
    /// スラスタの噴流（推力の向きの反対へ広がる）
    Plume,
    /// センサの視野（視線のまわり）
    FieldOfView,
    /// アンテナのビーム（ボアサイトのまわり。半頂角はビーム幅の半分）
    Beam,
}

/// 円錐を持つもの 1 つ（スラスタ・センサなど）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConeCarrier {
    pub id: String,
    pub kind: ConeKind,
    /// 1 部品に円錐が複数あるときの、どのノズルのものか（ノズルに分けていなければ無い）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub nozzle: Option<String>,
    /// 部品の原点の位置（機体座標系）[m]
    pub position: Vec3,
    /// 円錐の頂点（機体座標系）[m]。無ければ、軸が自身の箱から出る点（箱が無ければ部品の原点）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub apex: Option<Vec3>,
    /// 円錐が開く向き（機体座標系。噴流なら推力の反対。長さは問わず、零は不正）。読めなければ `None`
    #[serde(default)]
    pub axis: Option<Vec3>,
    /// 半頂角（読めなければ `None`）
    #[serde(default)]
    pub half_angle: Option<Qty<Angle>>,
    /// 取付先をたどった部品の ID（近いほうから）。この上にある部品（書かれた `apex` を箱が含まないものを除く）と、
    /// これを取付先とする部品は判定しない
    #[serde(default)]
    pub mount_ancestors: Vec<String>,
}

/// 円錐の遮りの確認の入力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConeClearanceInput {
    /// 寸法を持つ部品の箱（干渉の確認と同じ）
    pub boxes: Vec<InterferenceBox>,
    /// 寸法を持たないので判定しない部品の ID
    #[serde(default)]
    pub unsized_parts: Vec<String>,
    /// 円錐を持つもの
    pub carriers: Vec<ConeCarrier>,
    /// 頂点からの距離の上限（無ければ機体の大きさから決める）
    #[serde(default)]
    pub range: Option<Qty<Length>>,
    /// 承知済みの（担い手, 部品）の組（いま見ている配置に効くもの）
    #[serde(default)]
    pub acknowledged: Vec<Acknowledgement>,
    /// 可動範囲を走査する関節（無ければ書かれた姿勢だけ。固定の関節は書かれた角度の 1 つだけ）。担い手や箱が動く関節の
    /// `moves` に入っていれば、円錐の頂点・軸や箱がその関節の角度へ動く
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<SweptJoint>>"))]
    pub joints: Vec<SweptJoint>,
}

/// 判定しなかった担い手の理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ConeSkipReason {
    /// 円錐の軸（向きの属性）が読めない
    NoAxis,
    /// 軸が零・非有限
    InvalidAxis,
    /// 半頂角（属性）が無い
    NoHalfAngle,
    /// 半頂角が 0 より大きく 90° より小さい値でない
    InvalidHalfAngle,
}

/// 判定しなかった担い手。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConeCarrierSkipped {
    pub id: String,
    pub kind: ConeKind,
    /// 1 部品に円錐が複数あるときの、どのノズルのものか（ノズルに分けていなければ無い）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub nozzle: Option<String>,
    pub reason: ConeSkipReason,
}

/// 円錐の中に入る部品 1 つ。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConeObstruction {
    /// 円錐に入る箱の部品
    pub part: String,
    /// 軸から箱の点までの最小の角度（軸が箱に当たれば 0）
    pub min_angle: Qty<Angle>,
    /// 頂点から、箱のうち円錐の中にある部分までの最短距離
    pub min_distance: Qty<Length>,
    /// 設計者が承知済みとした組か（承知済みでも円錐に入る部品として残るが、判定は警告にしない）
    #[serde(default)]
    pub acknowledged: bool,
    /// 承知した理由（承知済みのときだけ）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<String>,
    /// 承知が形態を指していれば、その形態（取り消すときに同じ承知を指す。無ければすべての配置に効く承知）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub acknowledged_configuration: Option<String>,
}

/// 判定した円錐 1 つ。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConeReport {
    /// 担い手の部品
    pub id: String,
    pub kind: ConeKind,
    /// 1 部品に円錐が複数あるときの、どのノズルのものか（ノズルに分けていなければ無い）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub nozzle: Option<String>,
    pub half_angle: Qty<Angle>,
    /// 軸の向き（機体座標系の単位ベクトル）
    pub cone_axis: Vec3,
    /// 頂点（機体座標系）[m]
    pub apex: Vec3,
    /// 頂点からの距離の上限（使った値）
    pub range: Qty<Length>,
    /// 判定した箱の数（担い手自身と取付の連鎖の上の部品を除く）
    pub parts_judged: u32,
    /// 取付の連鎖の上にあるので判定しなかった箱の数（担い手自身は数えない）
    pub parts_in_mount_chain: u32,
    /// 円錐に入る部品（頂点に近い順）
    pub obstructions: Vec<ConeObstruction>,
}

/// 円錐の遮りの確認の出力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConeClearanceOutput {
    /// 使った距離の上限
    pub range: Qty<Length>,
    /// 上限が既定（機体の大きさから決めた値）か
    pub range_is_default: bool,
    /// 箱を持つ部品の数
    pub parts_with_box: u32,
    /// 判定した円錐の数
    pub cones_judged: u32,
    /// 部品が入っている円錐の数（承知済みの組も数える。承知でない組が入っている円錐の数は `obstructions` の `acknowledged` から数える）
    pub cones_obstructed: u32,
    /// 円錐ごとの結果（担い手の ID の昇順）
    pub cones: Vec<ConeReport>,
    /// 判定しなかった担い手
    pub skipped_carriers: Vec<ConeCarrierSkipped>,
    /// 寸法が無いので判定しなかった部品
    pub skipped: Vec<InterferenceSkipped>,
    /// 関節の可動範囲のどこかで円錐に入る部品（最悪の最小の角度が小さい順。承知済みも入る）。書かれた姿勢では入っていない部品と、
    /// 書かれた姿勢でも入っていて範囲で入り方が変わる部品（`at_written_pose`。その行は各円錐の `obstructions` にもあり、変わらない）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ConeRangeObstruction>>"))]
    pub joint_obstructions: Vec<ConeRangeObstruction>,
    /// 走査した関節（見落としの上限もここ）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<JointRangeSweep>>"))]
    pub joint_sweeps: Vec<JointRangeSweep>,
    /// 関節を同時に動かして判定した概要（走査した関節が 2 つ以上のときだけ）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub joint_combination: Option<JointPairCombination>,
    /// 値が不正で走査できなかった関節（その関節の可動範囲は確かめていない。書かれた姿勢の結果だけが残る。
    /// 走査を終えたかどうかは、終了コードや要約の文でなくこの欄で読む）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<UnsweptJoint>>"))]
    pub unswept_joints: Vec<UnsweptJoint>,
    /// 判定（円錐に入る部品ごとの警告。無ければ ok の 1 つ）
    pub checks: Vec<Check>,
}

/// 円錐の遮りの確認。
pub struct ConeClearance;

impl Analysis for ConeClearance {
    const ID: &'static str = "structure.cone_clearance";
    const TITLE: &'static str = "噴流・視野の遮り";
    const AREA: AnalysisArea = AnalysisArea::System(System::Structure);
    const KIND: AnalysisKind = AnalysisKind::Steady;
    const DESCRIPTION: &'static str = "スラスタの噴流・センサの視野・アンテナのビームの円錐に、機体の部品の箱が入っていないか（箱での近似。入っていれば警告）";
    const TITLE_EN: &'static str = "Plume and FoV clearance";
    const DESCRIPTION_EN: &'static str = "Whether the boxes of the spacecraft's own parts lie inside a thruster plume cone, a sensor field-of-view cone or an antenna beam cone (a box approximation; a hit is a warning)";
    type Input = ConeClearanceInput;
    type Output = ConeClearanceOutput;

    fn run(input: &Self::Input) -> Result<Self::Output, AnalysisError> {
        if let Some(r) = input.range {
            ensure_non_negative("Cone clearance range", r.value())?;
        }
        let (judged, mut skipped) = usable_boxes(&input.boxes, &input.unsized_parts);
        skipped.sort_by(|a, b| a.id.cmp(&b.id));
        let range = input
            .range
            .unwrap_or_else(|| default_range(&judged, &input.carriers, &input.joints));
        let placed: Vec<OrientedBox> = judged
            .iter()
            .map(|b| OrientedBox::from_size(b.position, b.orientation, b.size))
            .collect();
        let mut carriers: Vec<&ConeCarrier> = input.carriers.iter().collect();
        carriers.sort_by(|a, b| a.id.cmp(&b.id));
        let (cones, made, skipped_carriers) = judge_carriers(input, (&judged, &placed), range);
        let (swept, unswept_joints) = swept::sweep_joints(&made, &judged, &placed, &input.joints);
        let (combined, summary) = combined::combine(&made, &judged, &placed, &input.joints);
        let joint_combination = (swept.len() > 1).then_some(summary);
        let ranges = (&swept[..], &combined[..]);
        let joint_obstructions = merge(&cones, &judged, ranges, &input.acknowledged);
        let joint_sweeps: Vec<JointRangeSweep> = swept.into_iter().map(|j| j.sweep).collect();
        let checks = checks(
            &cones,
            skipped_carriers.len(),
            judged.len(),
            range,
            (&joint_obstructions, &joint_sweeps, &unswept_joints),
            joint_combination.as_ref(),
        );
        Ok(ConeClearanceOutput {
            range,
            range_is_default: input.range.is_none(),
            parts_with_box: count(judged.len()),
            cones_judged: count(cones.len()),
            cones_obstructed: count(
                cones
                    .iter()
                    .filter(|c| {
                        !c.obstructions.is_empty() || joint_obstructions.iter().any(|o| o.is_of(c))
                    })
                    .count(),
            ),
            cones,
            skipped_carriers,
            skipped,
            joint_obstructions,
            joint_sweeps,
            joint_combination,
            unswept_joints,
            checks,
        })
    }
}

/// 担い手ごとに（ID の昇順）、円錐を作って書かれた姿勢で判定する。判定した円錐の結果と、円錐（走査に使う）、判定しなかった担い手。
#[allow(clippy::type_complexity)]
fn judge_carriers<'a>(
    input: &'a ConeClearanceInput,
    (judged, placed): (&[&InterferenceBox], &[OrientedBox]),
    range: Qty<Length>,
) -> (
    Vec<ConeReport>,
    Vec<(&'a ConeCarrier, Cone)>,
    Vec<ConeCarrierSkipped>,
) {
    let mut carriers: Vec<&ConeCarrier> = input.carriers.iter().collect();
    carriers.sort_by(|a, b| a.id.cmp(&b.id));
    let (mut cones, mut made, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    for c in carriers {
        match cone_of(c, judged, placed, range) {
            Ok(cone) => {
                cones.push(report(
                    c,
                    &cone,
                    (judged, placed),
                    (range, &input.acknowledged),
                ));
                made.push((c, cone));
            }
            Err(reason) => skipped.push(ConeCarrierSkipped {
                id: c.id.clone(),
                kind: c.kind,
                nozzle: c.nozzle.clone(),
                reason,
            }),
        }
    }
    (cones, made, skipped)
}

/// 距離の上限の既定: 全部品の箱、担い手の位置、書かれた頂点に加えて、走査する関節が動かす物が届く全域を含む、軸平行な箱の対角線 [m]。
/// 書かれた頂点は、判定しない担い手のものも含める。
/// 関節が動かす物（箱・担い手の位置・書かれた頂点）は、支点のまわりの回転で支点からの距離が変わらないので、支点を中心に
/// 「支点から物の中心までの距離 + 箱を包む球の半径」を半径とする球の中のどこへでも動きうる。その球も含めるので、
/// 関節のどの角度でも、機体の 2 点（頂点と箱）の距離はこれを超えず、走査でも何も除かない（上限を書いた設計だけが除く）。
fn default_range(
    boxes: &[&InterferenceBox],
    carriers: &[ConeCarrier],
    joints: &[SweptJoint],
) -> Qty<Length> {
    let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut include = |p: Vec3, ext: Vec3| {
        lo = Vec3::new(
            lo.x.min(p.x - ext.x),
            lo.y.min(p.y - ext.y),
            lo.z.min(p.z - ext.z),
        );
        hi = Vec3::new(
            hi.x.max(p.x + ext.x),
            hi.y.max(p.y + ext.y),
            hi.z.max(p.z + ext.z),
        );
    };
    for b in boxes {
        let o = OrientedBox::from_size(b.position, b.orientation, b.size);
        let (u, h) = (o.axes(), o.half());
        // 箱の世界座標の各軸への張り出し `Σ_i h_i |u_i[k]|`
        let ext = Vec3::new(
            (0..3).map(|i| h[i] * u[i].x.abs()).sum(),
            (0..3).map(|i| h[i] * u[i].y.abs()).sum(),
            (0..3).map(|i| h[i] * u[i].z.abs()).sum(),
        );
        include(b.position, ext);
    }
    // 書かれた頂点は箱の外にもありうるので、部品の原点とともに含める
    let points = |c: &ConeCarrier| {
        [Some(c.position), c.apex]
            .into_iter()
            .flatten()
            .filter(|p| p.to_array().iter().all(|v| v.is_finite()))
    };
    for p in carriers.iter().flat_map(points) {
        include(p, Vec3::ZERO);
    }
    for joint in joints
        .iter()
        .filter(|j| j.fixed_angle.is_none_or(|a| a.value() != 0.0))
    {
        let mut reach: Option<f64> = None;
        let mut reaches = |centre: Vec3, radius: f64| {
            if centre.to_array().iter().all(|v| v.is_finite()) {
                let r = (centre - joint.pivot).norm() + radius;
                reach = Some(reach.map_or(r, |m| m.max(r)));
            }
        };
        for b in boxes.iter().filter(|b| joint.moves_part(&b.id)) {
            reaches(b.position, {
                let h = OrientedBox::from_size(b.position, b.orientation, b.size).half();
                (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt()
            });
        }
        for c in carriers.iter().filter(|c| joint.moves_part(&c.id)) {
            points(c).for_each(|p| reaches(p, 0.0));
        }
        if let Some(r) = reach.filter(|r| r.is_finite()) {
            include(joint.pivot, Vec3::new(r, r, r));
        }
    }
    // 連鎖した関節で動く物は、内側の関節が動かした先からさらに外側の関節が動かす
    let active: Vec<&SweptJoint> = joints
        .iter()
        .filter(|j| j.fixed_angle.is_none_or(|a| a.value() != 0.0))
        .collect();
    let bodies = boxes
        .iter()
        .map(|b| (b.id.as_str(), b.position, b.size.norm() / 2.0));
    let marks = carriers
        .iter()
        .flat_map(|c| points(c).map(|p| (c.id.as_str(), p, 0.0)));
    for (id, centre, radius) in bodies.chain(marks) {
        let (c, r) = reach_of(&active, id, (centre, radius));
        if r.is_finite() && active.iter().filter(|j| j.moves_part(id)).count() > 1 {
            include(c, Vec3::new(r, r, r));
        }
    }
    if lo.x > hi.x {
        return Qty::from_raw(0.0);
    }
    Qty::from_raw((hi - lo).norm())
}

/// 箱の中心から軸に沿って進み、最初に箱の面を通るまでの距離 [m]。`axis` は箱の座標の単位ベクトル、`half` は箱の辺の半分。
/// 箱が無ければ 0（部品の原点）。頂点を書いていない円錐はここから始まる。**この計算はここだけ**（判定と 3D の表示が共有する）。
pub fn own_box_exit(axis: [f64; 3], half: Option<[f64; 3]>) -> f64 {
    half.map_or(0.0, |half| {
        axis.into_iter()
            .zip(half)
            .map(|(a, h)| h / a.abs())
            .fold(f64::INFINITY, f64::min)
    })
}

/// 判定できる半頂角 [rad] か（0 より大きく 90° より小さい）。3D に描く噴流も同じ条件で選ぶ。
pub fn judgeable_half_angle(half: f64) -> bool {
    half.is_finite() && half > 0.0 && half < FRAC_PI_2
}

/// 担い手の円錐（頂点は、書かれた点か、軸が自身の箱から出る点）。作れなければ理由。
fn cone_of(
    c: &ConeCarrier,
    boxes: &[&InterferenceBox],
    placed: &[OrientedBox],
    range: Qty<Length>,
) -> Result<Cone, ConeSkipReason> {
    let axis = c.axis.ok_or(ConeSkipReason::NoAxis)?;
    let half = c.half_angle.ok_or(ConeSkipReason::NoHalfAngle)?.value();
    let unit = axis
        .normalized()
        .filter(|u| u.to_array().iter().all(|v| v.is_finite()))
        .ok_or(ConeSkipReason::InvalidAxis)?;
    if !judgeable_half_angle(half) {
        return Err(ConeSkipReason::InvalidHalfAngle);
    }
    let apex = c.apex.unwrap_or_else(|| {
        let own = boxes.iter().position(|b| b.id == c.id);
        let (axis, half) = match own {
            Some(i) => (
                placed[i].axes().map(|a| unit.dot(a)),
                Some(placed[i].half()),
            ),
            None => (unit.to_array(), None),
        };
        c.position + unit.scale(own_box_exit(axis, half))
    });
    Cone::new(apex, unit, half, Some(range.value())).ok_or(ConeSkipReason::InvalidAxis)
}

/// 円錐 1 つを全部品の箱と比べる。
fn report(
    c: &ConeCarrier,
    cone: &Cone,
    (boxes, placed): (&[&InterferenceBox], &[OrientedBox]),
    (range, acknowledged): (Qty<Length>, &[Acknowledgement]),
) -> ConeReport {
    let mut judged = 0;
    let mut related = 0;
    let mut obstructions = Vec::new();
    for (b, shape) in boxes.iter().zip(placed) {
        if b.id == c.id {
            continue;
        }
        if mount::skips(c, cone, b, shape) {
            related += 1;
            continue;
        }
        judged += 1;
        if let Some(hit) = contact(cone, shape) {
            let ack = find(acknowledged, &c.id, &b.id, true);
            obstructions.push(ConeObstruction {
                part: b.id.clone(),
                min_angle: Qty::from_raw(hit.min_angle),
                min_distance: Qty::from_raw(hit.min_distance),
                acknowledged: ack.is_some(),
                reason: ack.map(|a| a.reason.clone()),
                acknowledged_configuration: ack.and_then(|a| a.configuration.clone()),
            });
        }
    }
    obstructions.sort_by(|x, y| {
        x.min_distance
            .value()
            .total_cmp(&y.min_distance.value())
            .then_with(|| x.part.cmp(&y.part))
    });
    ConeReport {
        id: c.id.clone(),
        kind: c.kind,
        nozzle: c.nozzle.clone(),
        half_angle: Qty::from_raw(cone.half_angle),
        cone_axis: cone.axis,
        apex: cone.apex,
        range,
        parts_judged: count(judged),
        parts_in_mount_chain: count(related),
        obstructions,
    }
}

#[cfg(test)]
mod range_tests;
#[cfg(test)]
mod tests;
