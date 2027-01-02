//! 解決の計算（値の重ね合わせと SI 換算）。

use super::{
    Cell, Evidence, Origin, PoseSi, Resolved, ResolvedMount, ResolvedPart, ResolvedPort,
    ResolvedValue, SiScalar, SiValue,
};
use crate::design::{
    AttributeDef, CatalogItem, Design, EntityKey, Part, Pose, SourceKind, SourceMap,
};
use crate::id::Id;
use crate::value::units::to_si;
use crate::value::{Authored, Provenance, Scalar, Value, ValueError};
use std::collections::{BTreeMap, BTreeSet};

/// Design を解決する（純粋関数）。
pub fn resolve(design: &Design) -> Resolved {
    let parts: BTreeMap<_, _> = design
        .parts
        .iter()
        .map(|(id, part)| (id.clone(), resolve_part(design, part)))
        .collect();
    let configurations = design
        .configurations
        .values()
        .map(|c| {
            let id = c.id.as_str();
            (id.to_owned(), resolve_configuration(design, &parts, id))
        })
        .collect();
    Resolved {
        parts,
        configurations,
    }
}

/// 形態 `configuration` で解決した設計。違うのは取付の姿勢と関節の則だけなので、基準の解決済みの部品からその 2 つだけを
/// その形態のもの（`Design::pose_in`・`Design::joint_in`）で作り直す（値の重ね合わせは基準のまま）。
fn resolve_configuration(
    design: &Design,
    base: &BTreeMap<Id<Part>, ResolvedPart>,
    configuration: &str,
) -> Resolved {
    let parts = base
        .iter()
        .map(|(id, resolved)| {
            let mut resolved = resolved.clone();
            if let Some(part) = design.parts.get(id) {
                resolved.mount = resolve_mount(design, part, Some(configuration));
                resolved.root_pose = resolve_root_pose(design, part, Some(configuration));
                resolved.joint = resolve_joint(design, part, Some(configuration));
            }
            (id.clone(), resolved)
        })
        .collect();
    Resolved {
        parts,
        configurations: BTreeMap::new(),
    }
}

/// 形態での関節（モードの上書きは、モードを決める射影が `Design::joint_in` で引く）。
fn resolve_joint(
    design: &Design,
    part: &Part,
    configuration: Option<&str>,
) -> Option<super::JointSi> {
    let (joint, _) = design.joint_in(part, configuration, None)?;
    Some(super::joint::joint_si(&joint))
}

fn resolve_part(design: &Design, part: &Part) -> ResolvedPart {
    let catalog = part.catalog.as_ref().and_then(|c| design.catalog.get(c));
    let kind = design.part_kind_id(part).map(str::to_string);
    let mut ids: BTreeSet<String> = BTreeSet::new();
    if let Some(kind) = &kind {
        for k in design.kind_chain(kind) {
            ids.extend(k.required.iter().chain(&k.optional).map(|a| a.to_string()));
        }
    }
    if let Some(item) = catalog {
        ids.extend(item.attr.keys().map(|a| a.to_string()));
    }
    ids.extend(part.attr.keys().map(|a| a.to_string()));
    // 形が誤っていて読み込みが除いた値も、書かれていない属性にしない
    let malformed = [
        Some(EntityKey::Part(part.id.to_string())),
        part.catalog.clone().map(EntityKey::Catalog),
    ];
    for entity in malformed.iter().flatten() {
        ids.extend(
            design
                .malformed_attrs
                .get(entity)
                .into_iter()
                .flatten()
                .cloned(),
        );
    }
    let attr: BTreeMap<String, ResolvedValue> = ids
        .into_iter()
        .map(|id| {
            let value = resolve_attr(design, part, catalog, &id);
            (id, value)
        })
        .collect();
    let evidence = attr
        .values()
        .filter(|v| v.origin != Origin::Unset)
        .map(|v| v.evidence)
        .min()
        .unwrap_or(Evidence::Unsourced);
    ResolvedPart {
        id: part.id.to_string(),
        label: part
            .label
            .clone()
            .or_else(|| catalog.and_then(|c| c.label.clone())),
        parent: part.parent.clone(),
        system: design.system_of(part.id.as_str()),
        catalog: part.catalog.clone(),
        role: kind.as_deref().and_then(|k| design.kind_role(k)),
        states: kind
            .as_deref()
            .map(|k| design.kind_states(k).to_vec())
            .unwrap_or_default(),
        kind,
        count: part.count,
        redundancy: part.redundancy,
        maturity: part.maturity.or_else(|| catalog.and_then(|c| c.maturity)),
        attr,
        mount: resolve_mount(design, part, None),
        root_pose: resolve_root_pose(design, part, None),
        joint: resolve_joint(design, part, None),
        ports: resolve_ports(design, part, catalog),
        evidence,
    }
}

/// 1 つの属性を解決する（上書き → カタログ → 既定値）。上書きの形が誤っていれば、カタログの値や既定値に黙って替えず、
/// 読めない値にする。カタログの値の形が誤っているときは、上書きだけで値が決まる場合を除いて同じ。一部の状態だけを上書きして
/// いれば、その状態の値は残して読めない値にする（書かれた値だけで分かる上限の違反を見落とさないため）。
fn resolve_attr(
    design: &Design,
    part: &Part,
    catalog: Option<&CatalogItem>,
    id: &str,
) -> ResolvedValue {
    let over = part.attr.get(id);
    let base = catalog.and_then(|c| c.attr.get(id).map(|b| (c, b)));
    let part_key = EntityKey::Part(part.id.to_string());
    if design.is_malformed(&part_key, id) {
        return malformed_value(design, id, Origin::Override, &part_key);
    }
    let mut states_missing = false;
    if let Some(item) = catalog {
        let key = EntityKey::Catalog(item.id.clone());
        if design.is_malformed(&key, id) {
            let Some(over) = over else {
                return malformed_value(design, id, Origin::Catalog, &key);
            };
            states_missing = leaves_states(design.part_states(part), &over.value);
        }
    }
    let authored = match (over, base) {
        (Some(o), Some((item, b))) => merge_by_state(design.part_states(part), item, b, o),
        (Some(o), None) => o.clone(),
        (None, Some((item, b))) => return catalog_value(design, item, id, b),
        (None, None) => return unset_or_default(design.attribute(id)),
    };
    let loc = locate_attr(&design.source_map, part_key, id);
    ResolvedValue {
        malformed: states_missing,
        ..authored_value(design, id, authored, Origin::Override, None, loc)
    }
}

/// 状態ごとの上書きが、書いていない状態を残すか（その状態の値はカタログから来る。[`merge_by_state`]）。
fn leaves_states(states: &[String], over: &Value) -> bool {
    matches!(over, Value::ByState(cells) if states.iter().any(|s| !cells.contains_key(s)))
}

/// 書かれているのに、形が誤っていて読み込みが除いた値（値は無い。`entity` はそれを書いた部品かカタログ品）。
fn malformed_value(design: &Design, id: &str, origin: Origin, entity: &EntityKey) -> ResolvedValue {
    ResolvedValue {
        value: Cell::Unset,
        origin,
        evidence: Evidence::Unsourced,
        loc: design.source_map.locate(entity, &["attr", id]),
        malformed: true,
        ..unset_or_default(design.attribute(id))
    }
}

/// カタログ品に書かれた値を解決する（属性 ID → 値）。部品がその品を選んで上書きしていないときと同じ値
/// （出所は `catalog`、出典の無い値の根拠は品の `source` から）。カタログの画面が部品の値と同じ形で見せるのに使う。
pub fn resolve_catalog_item(
    design: &Design,
    item: &CatalogItem,
) -> BTreeMap<String, ResolvedValue> {
    item.attr
        .iter()
        .map(|(id, b)| (id.to_string(), catalog_value(design, item, id.as_str(), b)))
        .collect()
}

/// カタログ品の値 1 つ（部品から見たときも、品そのものを見るときも同じ）。
fn catalog_value(
    design: &Design,
    item: &CatalogItem,
    id: &str,
    authored: &Authored<Value>,
) -> ResolvedValue {
    let loc = locate_attr(&design.source_map, EntityKey::Catalog(item.id.clone()), id);
    authored_value(
        design,
        id,
        authored.clone(),
        Origin::Catalog,
        item.source.as_deref(),
        loc,
    )
}

/// 書かれた値 → 解決済みの値（SI・根拠・次元・表示単位）。`default_source` は出典の無い値に当てる出典。
fn authored_value(
    design: &Design,
    id: &str,
    authored: Authored<Value>,
    origin: Origin,
    default_source: Option<&str>,
    loc: Option<crate::design::Loc>,
) -> ResolvedValue {
    let def = design.attribute(id);
    let value = match si_value(&authored.value) {
        Ok(v) => Cell::Set(v),
        Err(_) => Cell::Unset,
    };
    ResolvedValue {
        value,
        origin,
        evidence: value_evidence(design, &authored, default_source),
        dimension: def.and_then(AttributeDef::declared_dimension),
        display_unit: def
            .map(|d| d.display_unit().to_string())
            .unwrap_or_default(),
        from: authored.from.clone(),
        authored: Some(authored.value),
        loc,
        malformed: false,
    }
}

fn locate_attr(map: &SourceMap, entity: EntityKey, id: &str) -> Option<crate::design::Loc> {
    map.locate(&entity, &["attr", id])
}

/// 状態ごとの値は状態ごとに上書きする（書かれていない状態はカタログの値のまま）。引き継いだセルには、そのセルの出典、無ければ
/// カタログ側の値の出典、それも無ければ品の `source` を付ける（上書きしていないときの根拠と同じにする）。
/// カタログの値が「どの状態でも同じ」（スカラー）で部品が状態ごとに書いているときは、部品が書いていない状態
/// （`states` は種別の語彙）にカタログの値を当てる。その値の出典も同じ順で決める。
fn merge_by_state(
    states: &[String],
    item: &CatalogItem,
    base: &Authored<Value>,
    over: &Authored<Value>,
) -> Authored<Value> {
    match (&base.value, &over.value) {
        (Value::ByState(b), Value::ByState(o)) => {
            let fallback = with_item_source(base.from.clone(), item);
            let mut merged: BTreeMap<_, _> = b
                .iter()
                .map(|(k, cell)| {
                    let mut cell = cell.clone();
                    if cell.from.is_none() {
                        cell.from.clone_from(&fallback);
                    } else {
                        cell.from = with_item_source(cell.from.take(), item);
                    }
                    (k.clone(), cell)
                })
                .collect();
            merged.extend(o.iter().map(|(k, v)| (k.clone(), v.clone())));
            Authored {
                value: Value::ByState(merged),
                from: over.from.clone(),
            }
        }
        (Value::Scalar(constant), Value::ByState(o)) => {
            let from = with_item_source(base.from.clone(), item);
            let mut merged: BTreeMap<String, Authored<Scalar>> = states
                .iter()
                .map(|s| {
                    let cell = Authored {
                        value: constant.clone(),
                        from: from.clone(),
                    };
                    (s.clone(), cell)
                })
                .collect();
            merged.extend(o.iter().map(|(k, v)| (k.clone(), v.clone())));
            Authored {
                value: Value::ByState(merged),
                from: over.from.clone(),
            }
        }
        _ => over.clone(),
    }
}

/// 出典 `from` の `source` が空なら品の `source` を補う（位置 `at`・メモ `note` は残す）。`from` が無ければ品の `source` だけの出典。
fn with_item_source(from: Option<Provenance>, item: &CatalogItem) -> Option<Provenance> {
    match from {
        Some(mut p) => {
            if p.source.is_none() {
                p.source = item.source.clone();
            }
            Some(p)
        }
        None => item.source.as_ref().map(|s| Provenance {
            source: Some(s.clone()),
            ..Provenance::default()
        }),
    }
}

fn unset_or_default(def: Option<&AttributeDef>) -> ResolvedValue {
    let (value, origin) = match def.and_then(|d| d.default) {
        Some(v) => (
            Cell::Set(SiValue::Scalar(SiScalar {
                value: v,
                min: None,
                max: None,
            })),
            Origin::KindDefault,
        ),
        None => (Cell::Unset, Origin::Unset),
    };
    // 既定値は仮定なので、根拠は placeholder（画面で「仮置き」と分かるように）。
    let evidence = if origin == Origin::KindDefault {
        Evidence::Placeholder
    } else {
        Evidence::Unsourced
    };
    ResolvedValue {
        value,
        origin,
        evidence,
        dimension: def.and_then(AttributeDef::declared_dimension),
        display_unit: def
            .map(|d| d.display_unit().to_string())
            .unwrap_or_default(),
        authored: None,
        from: None,
        loc: None,
        malformed: false,
    }
}

/// 書かれた値を SI に直す（単位の解析は sat-units）。
pub fn si_value(value: &Value) -> Result<SiValue, ValueError> {
    Ok(match value {
        Value::Scalar(s) => SiValue::Scalar(si_scalar(s)?),
        Value::ByState(m) => SiValue::ByState(
            m.iter()
                .map(|(k, v)| Ok((k.clone(), si_scalar(&v.value)?)))
                .collect::<Result<_, ValueError>>()?,
        ),
        Value::Vec3(v) => {
            let unit = v.unit.as_deref().unwrap_or("");
            SiValue::Vec3([to_si(v.x, unit)?, to_si(v.y, unit)?, to_si(v.z, unit)?])
        }
        Value::Quat(q) => SiValue::Quat([q.w, q.x, q.y, q.z]),
        Value::Tensor3(t) => {
            let mut m = [[0.0; 3]; 3];
            for (row, src) in m.iter_mut().zip(&t.m) {
                for (cell, v) in row.iter_mut().zip(src) {
                    *cell = to_si(*v, &t.unit)?;
                }
            }
            SiValue::Tensor3(m)
        }
        Value::Enum(s) => SiValue::Enum(s.clone()),
        Value::Bool(b) => SiValue::Bool(*b),
        Value::Text(s) => SiValue::Text(s.clone()),
        Value::Range(r) => SiValue::Range {
            min: to_si(r.min, &r.unit)?,
            max: to_si(r.max, &r.unit)?,
        },
        Value::Curve(c) => SiValue::Curve {
            at: c
                .at
                .iter()
                .map(|v| to_si(*v, &c.at_unit))
                .collect::<Result<_, _>>()?,
            values: c
                .values
                .iter()
                .map(|v| to_si(*v, &c.unit))
                .collect::<Result<_, _>>()?,
        },
        Value::Nozzles(n) => SiValue::Nozzles(crate::value::nozzle::si_nozzles(n)?),
        Value::Table(t) => SiValue::Table(t.clone()),
    })
}

fn si_scalar(s: &Scalar) -> Result<SiScalar, ValueError> {
    Ok(SiScalar {
        value: to_si(s.value, &s.unit)?,
        min: s.min.map(|m| to_si(m, &s.unit)).transpose()?,
        max: s.max.map(|m| to_si(m, &s.unit)).transpose()?,
    })
}

/// 値の根拠（状態ごとの値はその最弱値）。
fn value_evidence(design: &Design, value: &Authored<Value>, default: Option<&str>) -> Evidence {
    let own = evidence_of(design, value.from.as_ref(), default);
    match &value.value {
        Value::ByState(m) => m
            .values()
            .map(|c| evidence_of(design, c.from.as_ref().or(value.from.as_ref()), default))
            .min()
            .unwrap_or(own),
        _ => own,
    }
}

/// 出典の種類 → 根拠。出典が無い・未登録なら Unsourced。
pub fn evidence_of(design: &Design, from: Option<&Provenance>, default: Option<&str>) -> Evidence {
    let source = from.and_then(|f| f.source.as_deref()).or(default);
    match source.and_then(|s| design.sources.get(s)).map(|s| s.kind) {
        Some(SourceKind::Placeholder) => Evidence::Placeholder,
        Some(SourceKind::Judgement) => Evidence::Judgement,
        Some(SourceKind::Analysis) => Evidence::Analysis,
        Some(SourceKind::Datasheet) => Evidence::Datasheet,
        Some(SourceKind::Measured) => Evidence::Measured,
        None => Evidence::Unsourced,
    }
}

/// 書かれた姿勢を SI に直す（位置は m、回転は書かれたまま）。読めない値と有限でない位置は 0 / 恒等とみなす（check が報告する）。
pub fn pose_si(pose: Option<&Pose>) -> PoseSi {
    let Some(pose) = pose else {
        return PoseSi::IDENTITY;
    };
    let position = pose.position.as_ref().map_or([0.0; 3], |p| {
        let unit = crate::design::position_unit(p);
        [p.x, p.y, p.z].map(|v| {
            to_si(v, unit)
                .ok()
                .filter(|si| si.is_finite())
                .unwrap_or(0.0)
        })
    });
    let orientation = pose
        .orientation
        .as_ref()
        .map_or([1.0, 0.0, 0.0, 0.0], |q| [q.w, q.x, q.y, q.z]);
    PoseSi {
        position,
        orientation,
    }
}

/// 取付 1 段。姿勢は形態 `configuration`（`None` は基準）で有効な書かれた姿勢（`Design::pose_in`。**取付の姿勢を決めるのはここだけ**）。
fn resolve_mount(
    design: &Design,
    part: &Part,
    configuration: Option<&str>,
) -> Option<ResolvedMount> {
    let mount = part.mount.as_ref()?;
    let parent = design.parts.get(mount.on.as_str());
    let point_pose = mount
        .point
        .as_ref()
        .and_then(|p| parent.and_then(|parent| parent.mount_points.get(p)))
        .map_or(PoseSi::IDENTITY, |p| pose_si(Some(p)));
    Some(ResolvedMount {
        on: mount.on.to_string(),
        point: mount.point.clone(),
        point_pose,
        pose: pose_si(design.pose_in(part, configuration)),
    })
}

/// 取付を持たない部品（根）の `[pose]`（機体座標での姿勢）。形態 `configuration`（`None` は基準）で有効な書かれた姿勢
/// （`Design::pose_in`。書かれていなければ None）。取付のある部品は None。**根の姿勢を決めるのはここだけ**。
fn resolve_root_pose(design: &Design, part: &Part, configuration: Option<&str>) -> Option<PoseSi> {
    if part.mount.is_some() {
        return None;
    }
    design
        .pose_in(part, configuration)
        .map(|pose| pose_si(Some(pose)))
}

fn resolve_ports(
    design: &Design,
    part: &Part,
    catalog: Option<&CatalogItem>,
) -> BTreeMap<String, ResolvedPort> {
    let mut templates = BTreeMap::new();
    if let Some(kind) = design.part_kind_id(part) {
        for k in design.kind_chain(kind).into_iter().rev() {
            templates.extend(k.ports.iter().map(|(p, kind)| (p.clone(), *kind)));
        }
    }
    if let Some(item) = catalog {
        templates.extend(item.ports.iter().map(|(p, kind)| (p.clone(), *kind)));
    }
    let mut ports: BTreeMap<String, ResolvedPort> = templates
        .iter()
        .map(|(p, kind)| {
            (
                p.clone(),
                ResolvedPort {
                    net: None,
                    kind: Some(*kind),
                },
            )
        })
        .collect();
    for (name, binding) in &part.ports {
        let net = binding.net.as_ref().map(|n| n.to_string());
        let kind = net
            .as_deref()
            .and_then(|n| design.nets.get(n))
            .map(|n| n.kind)
            .or_else(|| templates.get(name).copied());
        ports.insert(name.clone(), ResolvedPort { net, kind });
    }
    ports
}
