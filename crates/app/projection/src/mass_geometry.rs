//! 乾燥時の質量特性の射影。姿勢系と推進系もこの入力を共有する。

use crate::body_boxes::placed;
use crate::context::Context;
use crate::malformed::optional;
use crate::missing::MissingInputs;
use crate::pose;
use crate::quantity::qty_opt;
use fune_model::Target;
use fune_model::design::BudgetKind;
use fune_model::design::JointLaw;
use fune_model::resolve::{JointSi, ResolvedPart};
use sat_analysis::aocs::rw_unloading::RwUnloadingJointInput;
use sat_analysis::joint::ThermalJoint;
use sat_analysis::structure::joint_range::travel;
use sat_analysis::structure::mass_properties::attitude::{
    AttitudeMassProperties, attitude_mass_properties,
};
use sat_analysis::structure::mass_properties::{
    MassPropertiesItem, MassPropertiesSummary, joint_combination, joint_sweeps,
};
use sat_analysis::structure::{
    MassPropertiesInput, MassPropertiesJoint, mass_properties as compute,
};
use sat_astro::math::Vec3;
use sat_units::typed::{Angle, Length, Mass, Qty};

/// 質量を持つ部品の質量特性の項目（位置は取付をたどった機体座標の部品原点。外形 `size` があれば箱として慣性を足す）。
/// `fixed` の関節が動かす部品は、書かれた角度に回した位置と姿勢（[`pose::fixed_motion`]）。
pub fn items(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<MassPropertiesItem> {
    let mut items = written_items(ctx, m);
    for it in &mut items {
        if let Some(motion) = pose::fixed_motion(ctx, &it.id, m) {
            *it = it.moved(&motion);
        }
    }
    items
}

/// [`items`] の、関節をどれも角度 0 に置いたもの（書かれた姿勢）。
fn written_items(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<MassPropertiesItem> {
    let mut out = Vec::new();
    for p in ctx.parts() {
        // 1 個あたりの質量と員数を渡す（員数を掛けるのは解析）。
        let Some(mass) = crate::parts::mass_or_missing(ctx, p, m) else {
            continue;
        };
        let at = placed(ctx, p);
        out.push(MassPropertiesItem {
            id: at.id,
            mass: Qty::from_raw(mass),
            count: p.count_or_one(),
            position: at.position,
            size: at.size,
            shape: at.shape,
            orientation: Some(at.orientation),
            inertia: None,
            moved_by: pose::moving_joints(ctx.mounted(&p.id), &p.id)
                .into_iter()
                .map(str::to_owned)
                .collect(),
        });
    }
    if out.is_empty() {
        m.push(Target::any_part("mass"), "No part with a mass");
    }
    out
}

/// 太陽を追う関節が動かす質量（駆動の角運動量と反トルクのため）。質量のある部品を動かす太陽追尾の関節が無ければ `None`。
/// 部品は関節をどれも角度 0 に置いた姿勢で渡し、解析がサンプルごとに関節の角度へ動かす。
pub(crate) fn joint_drive(
    ctx: &Context<'_>,
    m: &mut MissingInputs,
) -> Option<RwUnloadingJointInput> {
    let items = written_items(ctx, m);
    let moved = items.iter().filter(|it| !it.moved_by.is_empty());
    let joints = pose::joints_of(ctx, moved.map(|it| it.id.as_str()).collect(), m);
    joints
        .iter()
        .any(ThermalJoint::is_driven)
        .then_some(RwUnloadingJointInput { items, joints })
}

/// 可動範囲を走査する関節（`[joint]` を持つ部品の ID 順。`fixed` は角度が 1 つなので範囲が無く、含めない）。
/// 軸は部品座標から機体座標へ直し、回転の中心は部品の原点（機体座標）。取付の祖先に `fixed` の関節があれば、[`items`] と同じく
/// その角度に回した軸と中心にする。範囲が無ければ解析が全周として走査する。
/// 読めない範囲・走査できない範囲の関節は、不足入力に記録して除く（[`joint_range`]）。`fixed` の関節も、使えない角度・範囲・軸は記録する。
/// 関節がどの部品を動かすかは `pose::moving_joints`（項目の `moved_by`）。
pub fn joints(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<MassPropertiesJoint> {
    ctx.parts()
        .filter_map(|p| {
            let joint = ctx.joint(&p.id)?.joint;
            if joint.law == JointLaw::Fixed {
                // 走査はしないが、質量のある部品を動かさない関節でも、角度・範囲・軸の誤りを報告する（質量のある部品を動かす関節は
                // `items` も同じものを記録し、重複は `MissingInputs` がまとめる）
                pose::fixed_motion(ctx, &p.id, m);
                return None;
            }
            let range = joint_range(&p.id, &joint, m);
            let (pivot, axis, _) = pose::joint_pivot_axis(ctx.mounted(&p.id), &p.id)?;
            let mut axis = pose::unit_axis(&p.id, axis, m)?;
            let mut center = pivot;
            if let Some(motion) = pose::fixed_motion(ctx, &p.id, m) {
                axis = motion.rotation.rotate(axis);
                center = motion.point(center);
            }
            Some(MassPropertiesJoint {
                id: p.id.clone(),
                axis,
                pivot: center,
                range: range?,
            })
        })
        .collect()
}

/// 走査する関節の可動範囲（書かれていなければ `Some(None)`）。読めない範囲（[`pose::joint_range`]）と、走査できない範囲
/// （有限でない・`min < max` でない・広すぎる。判定は解析の [`travel`]）は、関節を持つ部品を名指しして不足入力に記録して `None`。
/// 質量のある部品を動かさない関節でも確かめる（ゼロの軸と同じ扱い）。
fn joint_range(
    id: &str,
    joint: &JointSi,
    m: &mut MissingInputs,
) -> Option<Option<[Qty<Angle>; 2]>> {
    let range = pose::joint_range(id, joint, m)?;
    match travel(id, range) {
        Ok(_) => Some(range),
        Err(e) => {
            let part = Target::Part { id: id.to_owned() };
            m.push(part, format!("Joint range (an angle) ({e})"));
            None
        }
    }
}

/// `structure.mass_properties`
pub fn mass_properties(ctx: &Context<'_>) -> Result<MassPropertiesInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let items = items(ctx, &mut m);
    let limit = ctx.budget_limit(BudgetKind::Mass);
    let target = Target::requirement(
        limit.as_ref().map_or("", |c| c.requirement.as_str()),
        Some("constraint.value"),
    );
    let max_mass = qty_opt::<Mass>(limit.as_ref().map(|c| &c.value), target, &mut m);
    let joints = joints(ctx, &mut m);
    m.finish(|| {
        Some(MassPropertiesInput {
            items,
            max_mass,
            com_box: None,
            joints,
        })
    })
}

/// 機体の質量特性（姿勢の解析に慣性を渡すため）。計算は `sat_analysis::structure::mass_properties`。
pub fn summary(ctx: &Context<'_>, m: &mut MissingInputs) -> Option<MassPropertiesSummary> {
    let items = items(ctx, m);
    summary_of(&items, m)
}

/// 項目 `items` の質量特性。計算できなければ不足入力に記録する。
fn summary_of(
    items: &[MassPropertiesItem],
    m: &mut MissingInputs,
) -> Option<MassPropertiesSummary> {
    match compute(items) {
        Ok(s) => Some(s),
        Err(e) => {
            let target = Target::any_part("mass");
            m.push(target, format!("Cannot compute the mass properties ({e})"));
            None
        }
    }
}

/// 機体の合計の質量だけを使う計算のためのもの。質量は関節の角度によらないので、関節の誤りでは止めない（外形も [`mass_and_center`] と同じ）。
pub(crate) fn total_mass(ctx: &Context<'_>, m: &mut MissingInputs) -> Option<Qty<Mass>> {
    // 任意なのは外形などで、読めない部品を除いた質量は使わない
    ctx.note_every_part();
    optional(ctx, |ctx| {
        let items = written_items(ctx, m);
        summary_of(&items, m)
    })
    .map(|s| s.total_mass)
}

/// 機体の合計の質量と重心だけを使う計算のための [`summary`]。部品の外形と形は慣性にしか効かないので、形の誤った外形では止めない。
pub(crate) fn mass_and_center(
    ctx: &Context<'_>,
    m: &mut MissingInputs,
) -> Option<(Qty<Mass>, Vec3)> {
    // 質量の不足は `items` が `m` に記録する。読めない部品を除いた質量と重心は使わない
    ctx.note_every_part();
    optional(ctx, |ctx| summary(ctx, m)).map(|s| (s.total_mass, s.center_of_mass))
}

/// 部品の外形が書かれているのに読めなければ、不足入力に記録する。
pub(crate) fn written_size(ctx: &Context<'_>, p: &ResolvedPart, m: &mut MissingInputs) {
    ctx.vec3_written::<Length>(p, "size", "Part size (lengths along x, y and z)", m);
}

/// 姿勢の解析に渡す質量特性: 見出しの質量特性（書かれた姿勢。`fixed` の関節は書かれた角度）と、関節の可動範囲での最悪値（慣性・重心の包絡。値の選び方は
/// `sat_analysis::structure::mass_properties::attitude`）。可動の関節が無い設計では最悪値も見出しの値のまま。
pub fn attitude(
    ctx: &Context<'_>,
    m: &mut MissingInputs,
) -> Option<(MassPropertiesSummary, AttitudeMassProperties)> {
    let items = items(ctx, m);
    // 質量のある部品の読めない外形は、点とみなさず不足入力にする（質量の無い部品の外形は慣性に入らない）
    for p in items.iter().filter_map(|i| ctx.part(i.id.as_str())) {
        written_size(ctx, p, m);
    }
    // 質量特性を作れなくても、関節の読めない値は報告する
    let joint_list = joints(ctx, m);
    let summary = summary_of(&items, m)?;
    // 解析が走らないとき（不足がある・入力の誤りだけを調べる文脈）は、角度ごとに質量特性を計算し直す走査を省く（返す値は使われない）
    let swept = if m.is_empty() && !ctx.is_inputs_only() {
        &joint_list[..]
    } else {
        &[]
    };
    let ranges = joint_sweeps(&items, swept)
        .and_then(|sweeps| Ok((sweeps, joint_combination(&items, swept)?)));
    let (sweeps, combined) = match ranges {
        Ok(s) => s,
        Err(e) => {
            m.push(
                Target::any_part("mass"),
                format!("Cannot sweep the joint range ({e})"),
            );
            return None;
        }
    };
    let basis = attitude_mass_properties(&summary, &sweeps, combined.as_ref());
    Some((summary, basis))
}
