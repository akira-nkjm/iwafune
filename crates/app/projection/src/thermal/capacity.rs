//! 熱容量が無い部品の扱い。質量が 0 の部品は、既定の 1 部品 1 節点では熱容量 0 の節点になる。
//! 取付先をたどって熱容量のある節点があれば、その節点にまとめる（[`lump_massless`]。表面・取付の結合・発熱は部品 → 節点の対応に従うので一緒に動き、
//! 熱の出入りは変わらない。まとめた記録は `thermal.massless_lumped` の通知で知らせる）。無ければ熱の解析は不足入力（`<部品>.mass`）として断る。
//! 解析を回さなくても `fune check` で分かるように、同じ節点の組み立て（[`super::network::nodes`]）と
//! 同じ判定（`ThermalNode::lacks_heat_capacity`。解析の入力検査もこれを使う）で、設計に熱の設定があるときだけ調べる（`thermal.zero_capacity`）。

use super::network::{node_part, nodes};
use super::{thermal, thermal_nodes};
use crate::context::Context;
use crate::missing::MissingInputs;
use fune_model::design::{EntityKey, ThermalNodeDef, ThermalNodes, ThermalSettings};
use fune_model::resolve::Resolved;
use fune_model::{Design, Diagnostic, Target};
use sat_analysis::thermal::network::ThermalNode;

/// 節点 `id`（定義 `def`）を、質量・比熱の分かる部品だけで組み立てる（熱容量の判定に使う。足りない値は数えない）。
/// 部品がどれも欠けていなければ `known` は真。
fn probe(ctx: &Context<'_>, id: &str, def: &ThermalNodeDef) -> (ThermalNode, bool) {
    let mut scratch = MissingInputs::new();
    let parts: Vec<_> = def
        .parts
        .iter()
        .filter_map(|pid| node_part(ctx, id, pid, &mut scratch))
        .collect();
    let known = parts.len() == def.parts.len();
    let node = ThermalNode {
        cell: None,
        id: id.to_owned(),
        parts,
        per_part: !def.lumped,
        fixed_temperature: None,
        required: Default::default(),
    };
    (node, known)
}

/// 熱容量が 0 の部品（質量 0。質量や比熱が無い部品は不足入力として残す）の節点を、取付先をたどって最初に見つかる
/// 熱容量のある節点にまとめる。取付先に熱容量のある節点が無ければそのまま（解析が不足入力にする）。`[nodes]` に書いた部品は動かさない。
/// 熱容量の有無は `ThermalNode::lacks_heat_capacity` で決める。
/// 升に分ける板（`[subdivide.<部品>]`。解析は 1 部品の節点だけを分けられる）の節点へはまとめない。
pub(super) fn lump_massless(
    ctx: &Context<'_>,
    s: &ThermalSettings,
    mut map: ThermalNodes,
) -> ThermalNodes {
    let lacks = |map: &ThermalNodes, node: &str| {
        map.iter()
            .find(|(id, _)| *id == node)
            .is_none_or(|(id, def)| probe(ctx, id, def).0.lacks_heat_capacity())
    };
    let candidates: Vec<String> = map
        .iter()
        .filter(|(_, def)| !def.lumped)
        .filter(|(id, def)| {
            let (node, known) = probe(ctx, id, def);
            known && node.lacks_heat_capacity()
        })
        .map(|(id, _)| id.to_owned())
        .collect();
    for part in candidates {
        let target = ctx
            .mounted(&part)
            .mount_ancestors(&part)
            .into_iter()
            .filter_map(|a| map.node_of(a).map(str::to_owned))
            .find(|n| *n != part && !s.subdivide.contains_key(n) && !lacks(&map, n));
        if let Some(node) = target {
            map.lump_into(&part, &node);
        }
    }
    map
}

/// 熱容量が無い節点の警告（熱の設定が無ければ空）。節点ごとに 1 件。
/// 質量が無い部品は解析では不足入力（`<部品>.mass`）になり、節点の熱容量にも数えない（その節点は熱容量が無い）。
pub fn check(design: &Design, resolved: &Resolved) -> Vec<Diagnostic> {
    let Some(settings) = design.analysis.thermal.as_ref() else {
        return Vec::new();
    };
    let Ok(ctx) = Context::new(design, resolved, None) else {
        return Vec::new();
    };
    let map = thermal_nodes(&ctx, settings);
    // 不足入力は解析が数える。ここでは節点の熱容量だけを見る（比熱が無い部品の節点は、原因が質量ではなく比熱なので飛ばす）
    let mut missing = MissingInputs::new();
    let found = nodes(&ctx, &map, "thermal.steady", &mut missing);
    let no_specific_heat: Vec<String> = missing
        .into_vec()
        .into_iter()
        .filter(|m| m.path.ends_with(".specific_heat"))
        .filter_map(|m| m.part)
        .collect();
    let lumped = map
        .lumps()
        .iter()
        .map(|(part, node)| lumped_note(part, node));
    let warnings = found
        .into_iter()
        .filter(|n| n.lacks_heat_capacity())
        .filter(|n| {
            map.iter()
                .find(|(id, _)| *id == n.id)
                .is_some_and(|(_, def)| def.parts.iter().all(|p| !no_specific_heat.contains(p)))
        })
        .filter_map(|n| diagnostic(design, &map, &n.id));
    lumped.chain(warnings).collect()
}

/// 熱容量の無い部品を取付先の節点にまとめたことの通知（部品 1 つにつき 1 件）。
fn lumped_note(part: &str, node: &str) -> Diagnostic {
    Diagnostic::info(
        "thermal.massless_lumped",
        format!(
            "Part `{part}` has no mass, so the thermal analyses lump it into node `{node}`, the node of the part it is mounted on \
             (its surfaces, mount couplings and dissipation go with it, and its heat capacity is zero). \
             Give the part a mass to make it a node of its own, or list it in `analysis.thermal.nodes` to choose the node"
        ),
    )
    .with_target(Target::attr(part, "mass"))
}

fn diagnostic(
    design: &Design,
    map: &fune_model::design::ThermalNodes,
    node: &str,
) -> Option<Diagnostic> {
    let (_, def) = map.iter().find(|(id, _)| *id == node)?;
    if def.lumped {
        let parts = def.parts.join("`, `");
        let message = format!(
            "Thermal node `{node}` (parts `{parts}`) has no heat capacity: mass × count × specific heat is zero or missing for every part, \
             and the thermal analyses refuse such a node. Give one of the parts a mass, or list a part that has one in `analysis.thermal.nodes.{node}`"
        );
        return Some(
            Diagnostic::warning("thermal.zero_capacity", message)
                .with_target(thermal(&["nodes", node]))
                .at(design
                    .source_map
                    .locate(&EntityKey::Setting(thermal(&[])), &["nodes", node])),
        );
    }
    let message = format!(
        "Part `{node}` has zero or missing mass, so its own thermal node has no heat capacity (mass × count × specific heat) and the thermal analyses refuse it. \
         Give the part a mass, or lump it into the node of a part that has one in `analysis.thermal.nodes` \
         (a massless part mounted on a part with heat capacity is lumped into that part's node automatically; for example `fune set analysis.thermal.nodes.<NODE> \"<PART>, {node}\"`)"
    );
    Some(
        Diagnostic::warning("thermal.zero_capacity", message)
            .with_target(Target::attr(node, "mass"))
            .at(design
                .source_map
                .locate(&EntityKey::Part(node.to_owned()), &["attr", "mass"])),
    )
}
