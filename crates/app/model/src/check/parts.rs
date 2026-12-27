//! 部品・グループ・カタログ品の検査（ID・定義の参照・属性・取付・ポート）。

use super::Ctx;
use super::values::check_value_against;
use crate::chain::chain;
use crate::design::refs::{TANK_ATTR, tank_of};
use crate::design::{EntityKey, Part, Pose, position_unit};
use crate::path::{AttrPath, PortRef};
use crate::role::Role;
use crate::target::Target;
use crate::value::list_from_text;
use crate::value::units::expect_dimension;

/// 部品とグループ。
pub(super) fn check_parts(ctx: &mut Ctx) {
    check_system_dirs(ctx);
    let design = ctx.design;
    for part in design.parts.values() {
        let entity = EntityKey::Part(part.id.to_string());
        check_definition(ctx, part, &entity);
        check_part_attrs(ctx, part, &entity);
        check_mount(ctx, part, &entity);
        check_tank_ref(ctx, part, &entity);
        check_ports(ctx, part, &entity);
    }
    check_attr_part_refs(ctx);
}

/// 独自の属性（定義が `references = "part"`。`tank` 以外）が指す部品があること。
fn check_attr_part_refs(ctx: &mut Ctx) {
    let design = ctx.design;
    for (owner, attr, to) in design.part_attr_refs() {
        if !design.parts.contains_key(to) {
            let entity = EntityKey::Part(owner.id.to_string());
            ctx.error(
                "ref.part",
                &entity,
                &["attr", attr],
                Some(Target::attr(owner.id.as_str(), attr)),
                format!("Part `{to}` (the value of attribute `{attr}`) is not defined"),
            );
        }
    }
}

/// スラスタが推薬を取るタンク（`[attr.tank]`）: 部品が無ければ誤り、あっても役割が `propellant_tank` でなければ警告。
/// 推薬の名前の食い違い（解決後の値が要る）と「どのスラスタも取らないタンク」は `fune_projection::propulsion::tanks` が見る。
fn check_tank_ref(ctx: &mut Ctx, part: &Part, entity: &EntityKey) {
    let Some(tank) = tank_of(part) else {
        return;
    };
    let design = ctx.design;
    let target = Some(Target::attr(part.id.as_str(), TANK_ATTR));
    let keys = ["attr", TANK_ATTR];
    let Some(found) = design.parts.get(tank) else {
        ctx.error(
            "ref.part",
            entity,
            &keys,
            target,
            format!("Tank part `{tank}` is not defined"),
        );
        return;
    };
    let is_tank = design
        .part_kind_id(found)
        .and_then(|k| design.kind_role(k))
        .is_some_and(|r| r == Role::PropellantTank);
    if !is_tank {
        ctx.warning(
            "propulsion.tank_role",
            entity,
            &keys,
            target,
            format!("Part `{tank}` is not a propellant tank (role = propellant_tank)"),
        );
    }
}

/// 最上位ディレクトリが系の ID でないとき（機構・ハーネスなどの組立品の置き場）は、info で知らせるだけにする。
/// 「解析を持つ系」と「製品ツリーの最上位」は別の概念で、系を決めるのは `Design::system_of`（場所 → 役割 → なし）。
/// 系でない最上位の下の部品は、役割から系が決まらなければ系なし（バジェットの「その他」の行）になる。
fn check_system_dirs(ctx: &mut Ctx) {
    use crate::design::{AnalysisSystem, NodeRef};
    let design = ctx.design;
    let roots: std::collections::BTreeSet<NodeRef> = design
        .parts
        .values()
        .filter_map(|p| {
            design
                .ancestors(&NodeRef::Part(p.id.clone()))
                .last()
                .cloned()
        })
        .collect();
    let systems = AnalysisSystem::ALL
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    for root in roots {
        let id = root.id();
        if id.parse::<AnalysisSystem>().is_err() {
            ctx.info(
                "part.system_dir",
                &EntityKey::Part(id.to_owned()),
                &[],
                Some(Target::Group { id: id.to_owned() }),
                format!(
                    "Top-level directory `{id}` of parts/ is not a subsystem ID ({systems}); its parts belong to a subsystem only through their kind's role"
                ),
            );
        }
    }
}

/// カタログ・種別の参照。
fn check_definition(ctx: &mut Ctx, part: &Part, entity: &EntityKey) {
    let design = ctx.design;
    let id = part.id.to_string();
    let item = part.catalog.as_ref().map(|c| (c, design.catalog.get(c)));
    if let Some((reference, None)) = item {
        ctx.error(
            "ref.catalog",
            entity,
            &["catalog"],
            Some(Target::field(&id, "catalog")),
            format!("Catalog item `{reference}` is not defined"),
        );
    }
    if let Some(kind) = &part.kind {
        if design.kind(kind.as_str()).is_none() {
            ctx.error(
                "ref.kind",
                entity,
                &["kind"],
                Some(Target::field(&id, "kind")),
                format!("Kind `{kind}` is not defined"),
            );
        } else if let Some((_, Some(item))) = item
            && item.kind != *kind
        {
            ctx.error(
                "kind.catalog_mismatch",
                entity,
                &["kind"],
                Some(Target::field(&id, "kind")),
                format!(
                    "Kind `{kind}` differs from the catalog item's kind `{}`",
                    item.kind
                ),
            );
        }
    }
    check_count_and_candidates(ctx, part, entity);
}

/// 定義の有無・トレード候補・員数。
fn check_count_and_candidates(ctx: &mut Ctx, part: &Part, entity: &EntityKey) {
    let design = ctx.design;
    let id = part.id.to_string();
    if part.catalog.is_none() && part.kind.is_none() {
        ctx.error(
            "part.no_definition",
            entity,
            &[],
            Some(Target::Part { id: id.clone() }),
            "The part has neither `catalog` nor `kind`",
        );
    }
    for candidate in &part.candidates {
        if !design.catalog.contains_key(candidate) {
            ctx.error(
                "ref.catalog",
                entity,
                &["candidates"],
                Some(Target::field(&id, "candidates")),
                format!("Candidate catalog item `{candidate}` is not defined"),
            );
        }
    }
    if part.count == 0 {
        ctx.error(
            "part.count",
            entity,
            &["count"],
            Some(Target::field(&id, "count")),
            "The count is 0",
        );
    }
}

/// 上書きの値と、必須の属性の欠け。
fn check_part_attrs(ctx: &mut Ctx, part: &Part, entity: &EntityKey) {
    let design = ctx.design;
    let id = part.id.to_string();
    let states = design.part_states(part).to_vec();
    for (attr, authored) in &part.attr {
        let path = Some(Target::attr(&id, attr.as_str()));
        let Some(def) = design.attribute(attr.as_str()) else {
            ctx.error(
                "ref.attribute",
                entity,
                &["attr", attr.as_str()],
                path,
                format!("Attribute `{attr}` has no definition (add one in defs/attribute/)"),
            );
            continue;
        };
        for (severity, code, message) in check_value_against(def, &authored.value, &states) {
            ctx.report(
                severity,
                code,
                entity,
                &["attr", attr.as_str()],
                path.clone(),
                message,
            );
        }
    }
    let Some(kind) = design.part_kind_id(part) else {
        return;
    };
    let catalog = part.catalog.as_ref().and_then(|c| design.catalog.get(c));
    // 形が誤っていて読み込みが除いた値は、書かれていないのではない（誤りは `value.syntax` が知らせる）
    let malformed = |attr: &str| {
        design.is_malformed(entity, attr)
            || catalog.is_some_and(|c| design.is_malformed(&EntityKey::Catalog(c.id.clone()), attr))
    };
    for k in design.kind_chain(kind) {
        for attr in &k.required {
            let present = part.attr.contains_key(attr.as_str())
                || malformed(attr.as_str())
                || catalog.is_some_and(|c| c.attr.contains_key(attr.as_str()))
                || design
                    .attribute(attr.as_str())
                    .is_some_and(|d| d.default.is_some());
            if !present {
                ctx.warning(
                    "attr.missing",
                    entity,
                    &["attr"],
                    Some(Target::attr(&id, attr.as_str())),
                    format!("Required attribute `{attr}` is not set (kind `{}`)", k.id),
                );
            }
        }
    }
}

/// 取付先・取付点・循環・姿勢。
fn check_mount(ctx: &mut Ctx, part: &Part, entity: &EntityKey) {
    let design = ctx.design;
    let id = part.id.to_string();
    let target = || Some(Target::Mount { part: id.clone() });
    if let Some(mount) = &part.mount {
        if let Some(load) = &mount.load {
            check_mount_load(ctx, entity, &id, load);
        }
        match design.parts.get(mount.on.as_str()) {
            None => ctx.error(
                "ref.mount",
                entity,
                &["mount", "on"],
                target(),
                format!("Mount target part `{}` is not defined", mount.on),
            ),
            Some(parent) => {
                if let Some(point) = &mount.point
                    && !parent.mount_points.contains_key(point)
                {
                    ctx.error(
                        "ref.mount_point",
                        entity,
                        &["mount", "point"],
                        target(),
                        format!("Part `{}` has no mount point `{point}`", mount.on),
                    );
                }
                if mount_cycle(design, part) {
                    ctx.error(
                        "mount.cycle",
                        entity,
                        &["mount"],
                        target(),
                        "The mount chain is circular",
                    );
                }
            }
        }
    }
    if let Some(pose) = &part.pose {
        check_pose(ctx, entity, &["pose"], Some(Target::pose(&id, None)), pose);
    }
    for (name, pose) in &part.mount_points {
        let keys = ["mount_points", name.as_str()];
        check_pose(
            ctx,
            entity,
            &keys,
            Some(Target::pose(&id, Some(name))),
            pose,
        );
    }
}

fn check_mount_load(ctx: &mut Ctx, entity: &EntityKey, id: &str, load: &crate::design::MountLoad) {
    let target = || {
        Some(Target::Mount {
            part: id.to_owned(),
        })
    };
    if load.fastener_count == Some(0) {
        ctx.error(
            "mount.fastener_count",
            entity,
            &["mount", "load", "fastener_count"],
            target(),
            "Fastener count must be at least one",
        );
    }
    for (key, dimension, quantity) in load.allowables() {
        let Some(q) = quantity else { continue };
        let message = match q.si_as(dimension) {
            Ok(value) if value.is_finite() && value > 0.0 => continue,
            Ok(_) => format!("{key} must be finite and positive"),
            Err(err) => format!("{key}: {err}"),
        };
        ctx.error(
            "mount.allowable",
            entity,
            &["mount", "load", key],
            target(),
            message,
        );
    }
}

fn mount_cycle(design: &crate::design::Design, part: &Part) -> bool {
    let mut parts = chain(
        Some(part),
        |p: &&Part| p.id.as_str(),
        |p| {
            p.mount
                .as_ref()
                .and_then(|m| design.parts.get(m.on.as_str()))
        },
    );
    parts.by_ref().for_each(drop);
    parts.cycled()
}

/// 姿勢 1 つ（部品の `pose`・取付点の姿勢・形態の `[pose.<部品>]`）。`keys` は診断の位置（ファイルの中のキーの列）、
/// `target` は診断の対象。**姿勢の検査はここだけ**（形態の検査も使う）。
pub(super) fn check_pose(
    ctx: &mut Ctx,
    entity: &EntityKey,
    keys: &[&str],
    target: Option<Target>,
    pose: &Pose,
) {
    let target = || target.clone();
    if let Some(p) = &pose.position
        && let Err(e) = expect_dimension(position_unit(p), "Length")
    {
        let code = match e {
            crate::value::ValueError::Dimension { .. } => "unit.dimension",
            _ => "unit.parse",
        };
        ctx.error(code, entity, keys, target(), e.to_string());
    }
    if let Some(q) = &pose.orientation {
        let norm = (q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z).sqrt();
        if !norm.is_finite() || (norm - 1.0).abs() > super::UNIT_NORM_TOLERANCE {
            ctx.error(
                "pose.quaternion_norm",
                entity,
                keys,
                target(),
                format!("The attitude quaternion does not have norm 1 ({norm:.4})"),
            );
        }
    }
}

/// ポート → ネットの参照。
fn check_ports(ctx: &mut Ctx, part: &Part, entity: &EntityKey) {
    let design = ctx.design;
    for (port, binding) in &part.ports {
        if let Some(net) = &binding.net
            && !design.nets.contains_key(net.as_str())
        {
            ctx.error(
                "ref.net",
                entity,
                &["ports", port.as_str(), "net"],
                Some(Target::Port(PortRef {
                    part: part.id.to_string(),
                    port: port.to_string(),
                })),
                format!("Net `{net}` is not defined"),
            );
        }
    }
}

/// カタログ品のタグの検査。タグは `fune catalog set <品> tags <値>` の並びの書式でそのまま読み直せる文字列
/// （空でない・前後に空白が無い・区切りの `,` を含まない）で、同じ品の中で重複しない。
fn check_tags(ctx: &mut Ctx, entity: &EntityKey, tags: &[String]) {
    for (i, tag) in tags.iter().enumerate() {
        if list_from_text(tag).as_slice() != std::slice::from_ref(tag) {
            ctx.error(
                "catalog.tag_text",
                entity,
                &["tags"],
                None,
                format!(
                    "Tag `{tag}` cannot be used. It must be non-empty, have no leading or trailing whitespace, and not contain `,`"
                ),
            );
        } else if tags[..i].contains(tag) {
            ctx.error(
                "catalog.tag_duplicate",
                entity,
                &["tags"],
                None,
                format!("Tag `{tag}` is duplicated. Keep only one"),
            );
        }
    }
}

/// カタログ品（種別の参照と値）。属性 ID が部品のフィールド名と重なっていないかも見る。
pub(super) fn check_catalog(ctx: &mut Ctx) {
    let design = ctx.design;
    for item in design.catalog.values() {
        let entity = EntityKey::Catalog(item.id.clone());
        check_tags(ctx, &entity, &item.tags);
        if design.kind(item.kind.as_str()).is_none() {
            ctx.error(
                "ref.kind",
                &entity,
                &["kind"],
                Some(Target::Catalog {
                    id: item.id.to_string(),
                    attr: None,
                }),
                format!("Kind `{}` is not defined", item.kind),
            );
            continue;
        }
        let states = design.kind_states(item.kind.as_str()).to_vec();
        for (attr, authored) in &item.attr {
            let keys = ["attr", attr.as_str()];
            let path = Some(Target::Catalog {
                id: item.id.to_string(),
                attr: Some(AttrPath {
                    attr: attr.to_string(),
                    state: None,
                }),
            });
            match design.attribute(attr.as_str()) {
                Some(def) => {
                    for (sev, code, msg) in check_value_against(def, &authored.value, &states) {
                        ctx.report(sev, code, &entity, &keys, path.clone(), msg);
                    }
                }
                None => ctx.error(
                    "ref.attribute",
                    &entity,
                    &keys,
                    path,
                    format!("Attribute `{attr}` has no definition"),
                ),
            }
        }
    }
}
