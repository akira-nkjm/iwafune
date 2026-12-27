//! 乾燥時の質量特性の射影。姿勢系と推進系もこの入力を共有する。

use crate::body_boxes::placed;
use crate::context::Context;
use crate::malformed::optional;
use crate::missing::MissingInputs;
use crate::pose;
use crate::quantity::{qty_opt, si};
use fune_model::Target;
use fune_model::design::BudgetKind;
use fune_model::design::JointLaw;
use fune_model::resolve::ResolvedPart;
use fune_model::value::Quantity;
use sat_analysis::structure::joint_range::travel;
use sat_analysis::structure::mass_properties::attitude::{
    AttitudeMassProperties, attitude_mass_properties,
};
use sat_analysis::structure::mass_properties::{
    MassPropertiesItem, MassPropertiesSummary, joint_sweeps,
};
use sat_analysis::structure::{
    MassPropertiesInput, MassPropertiesJoint, mass_properties as compute,
};
use sat_astro::math::Vec3;
use sat_units::typed::{Angle, Length, Mass, Qty};

/// 質量を持つ部品の質量特性の項目（位置は取付をたどった機体座標の部品原点。外形 `size` があれば箱として慣性を足す）。
pub fn items(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<MassPropertiesItem> {
    let mut out = Vec::new();
    for p in ctx.resolved.parts.values() {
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
            moved_by: pose::moving_joints(ctx.resolved, &p.id)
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

/// 可動範囲を走査する関節（`[joint]` を持つ部品の ID 順。`fixed` は角度が 1 つなので範囲が無く、含めない）。
/// 軸は部品座標から機体座標へ直し、回転の中心は部品の原点（機体座標）。範囲が無ければ解析が全周として走査する。
/// 読めない範囲・走査できない範囲の関節は、不足入力に記録して除く（[`joint_range`]）。
/// 関節がどの部品を動かすかは `pose::moving_joints`（項目の `moved_by`）。
pub fn joints(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<MassPropertiesJoint> {
    ctx.resolved
        .parts
        .values()
        .filter_map(|p| {
            p.joint.as_ref().filter(|j| j.law != JointLaw::Fixed)?;
            let range = joint_range(ctx, p, m);
            let (pivot, axis, _) = pose::joint_pivot_axis(ctx.resolved, &p.id)?;
            Some(MassPropertiesJoint {
                id: p.id.clone(),
                axis: pose::unit_axis(&p.id, axis, m)?,
                pivot,
                range: range?,
            })
        })
        .collect()
}

/// 関節の可動範囲（書かれていなければ `Some(None)`）。読めない単位と、走査できない範囲（有限でない・`min < max` でない・広すぎる。
/// 判定は解析の [`travel`]）は、関節を持つ部品を名指しして不足入力に記録して `None`。
/// 質量のある部品を動かさない関節でも確かめる（ゼロの軸と同じ扱い）。
fn joint_range(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    m: &mut MissingInputs,
) -> Option<Option<[Qty<Angle>; 2]>> {
    let mut problem = |e: String| {
        let part = Target::Part { id: p.id.clone() };
        m.push(part, format!("Joint range (an angle) ({e})"));
    };
    // 換算済みの範囲は読めない単位を 0 とみなすので、書かれた単位を確かめる
    let written = ctx.design.parts.get(p.id.as_str());
    let written = written.and_then(|p| p.joint.as_ref()?.range.as_ref());
    if let Some(range) = written
        && let Err(e) = si::<Angle>(&Quantity::new(range.min, range.unit.clone()))
    {
        problem(e);
        return None;
    }
    let range = p.joint.as_ref()?.range;
    let range = range.map(|r| r.map(Qty::from_raw));
    match travel(&p.id, range) {
        Ok(_) => Some(range),
        Err(e) => {
            problem(e.to_string());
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
    match compute(&items) {
        Ok(s) => Some(s),
        Err(e) => {
            let target = Target::any_part("mass");
            m.push(target, format!("Cannot compute the mass properties ({e})"));
            None
        }
    }
}

/// 機体の合計の質量と重心だけを使う計算のための [`summary`]。部品の外形と形は慣性にしか効かないので、形の誤った外形では止めない。
pub(crate) fn mass_and_center(
    ctx: &Context<'_>,
    m: &mut MissingInputs,
) -> Option<(Qty<Mass>, Vec3)> {
    // 質量の不足は `items` が `m` に記録する
    optional(ctx, |ctx| summary(ctx, m)).map(|s| (s.total_mass, s.center_of_mass))
}

/// 部品の外形が書かれているのに読めなければ、不足入力に記録する。
pub(crate) fn written_size(ctx: &Context<'_>, p: &ResolvedPart, m: &mut MissingInputs) {
    ctx.vec3_written::<Length>(p, "size", "Part size (lengths along x, y and z)", m);
}

/// 姿勢の解析に渡す質量特性: 書かれた姿勢の質量特性と、関節の可動範囲での最悪値（慣性・重心の包絡。値の選び方は
/// `sat_analysis::structure::mass_properties::attitude`）。関節が無い設計では最悪値も書かれた姿勢の値のまま。
pub fn attitude(
    ctx: &Context<'_>,
    m: &mut MissingInputs,
) -> Option<(MassPropertiesSummary, AttitudeMassProperties)> {
    let items = items(ctx, m);
    // 質量のある部品の読めない外形は、点とみなさず不足入力にする（質量の無い部品の外形は慣性に入らない）
    for p in items
        .iter()
        .filter_map(|i| ctx.resolved.parts.get(i.id.as_str()))
    {
        written_size(ctx, p, m);
    }
    // 質量特性を作れなくても、関節の読めない値は報告する
    let joint_list = joints(ctx, m);
    let summary = match compute(&items) {
        Ok(s) => s,
        Err(e) => {
            m.push(
                Target::any_part("mass"),
                format!("Cannot compute the mass properties ({e})"),
            );
            return None;
        }
    };
    // 解析が走らないとき（不足がある・入力の誤りだけを調べる文脈）は、角度ごとに質量特性を計算し直す走査を省く（返す値は使われない）
    let swept = if m.is_empty() && !ctx.is_inputs_only() {
        &joint_list[..]
    } else {
        &[]
    };
    let sweeps = match joint_sweeps(&items, swept) {
        Ok(s) => s,
        Err(e) => {
            m.push(
                Target::any_part("mass"),
                format!("Cannot sweep the joint range ({e})"),
            );
            return None;
        }
    };
    let basis = attitude_mass_properties(&summary, &sweeps);
    Some((summary, basis))
}
