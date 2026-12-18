//! 出典の検査: 出典の欄の形（日付・SHA-256）、値とカタログ品（`source`・`datasheet`）と網・ハーネス・マヌーバの量からの出典の参照、
//! 書き込めないカタログ（共有カタログ）の品が公開できない出典を使っていないか（docs/model.md §7.8）。

use super::Ctx;
use crate::design::EntityKey;
use crate::design::source::is_location;
use crate::path::{AttrPath, ParamPath};
use crate::target::Target;
use crate::value::{Authored, Value, is_calendar_date};

/// 出典のすべての検査。
pub(super) fn check_sources(ctx: &mut Ctx) {
    check_source_fields(ctx);
    let uses = source_uses(ctx);
    check_refs(ctx, &uses);
    check_restricted(ctx, &uses);
}

/// SHA-256 の 16 進数の桁数。
const SHA256_HEX_LEN: usize = 64;

/// 出典の欄の形（`sha256` は 64 桁の 16 進数、`date`・`retrieved` は `YYYY-MM-DD`）。
fn check_source_fields(ctx: &mut Ctx) {
    let design = ctx.design;
    for source in design.sources.values() {
        let id = source.id.as_str();
        let entity = EntityKey::Source(id.to_owned());
        let target = || Some(Target::Source { id: id.to_owned() });
        if let Some(hash) = &source.sha256
            && !(hash.len() == SHA256_HEX_LEN && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            ctx.error(
                "source.sha256",
                &entity,
                &["sha256"],
                target(),
                format!("sha256 must be 64 hexadecimal digits (`{hash}`)"),
            );
        }
        for (key, date) in [("date", &source.date), ("retrieved", &source.retrieved)] {
            if let Some(date) = date
                && !is_calendar_date(date)
            {
                ctx.error(
                    "source.date",
                    &entity,
                    &[key],
                    target(),
                    format!("{key} must be a date like `2026-10-15` (`{date}`)"),
                );
            }
        }
    }
}

/// 出典を参照している所 1 つ。
struct SourceUse<'a> {
    entity: EntityKey,
    /// 位置を引くキー（`["attr", "mass"]`・`["datasheet"]`）
    keys: Vec<String>,
    target: Target,
    source: std::borrow::Cow<'a, str>,
    /// カタログ品の参照なら、その品の ID（`local/rw_10mNms`）
    item: Option<&'a str>,
    /// カタログ品の `datasheet` からの参照か
    datasheet: bool,
}

/// 部品とカタログ品の値の `from.source`、カタログ品の `source`・`datasheet` を集める。
fn source_uses<'a>(ctx: &Ctx<'a>) -> Vec<SourceUse<'a>> {
    let design = ctx.design;
    let mut out = Vec::new();
    for part in design.parts.values() {
        let id = part.id.as_str();
        for (attr, v) in &part.attr {
            let target = |state: Option<&str>| {
                Target::Param(ParamPath::Attr {
                    part: id.to_owned(),
                    attr: attr.to_string(),
                    state: state.map(str::to_owned),
                })
            };
            let entity = EntityKey::Part(id.to_owned());
            value_uses(&mut out, &entity, attr.as_str(), v, None, target);
        }
    }
    for r in design.requirements.values() {
        if let Some(source) = r.source.as_ref() {
            out.push(SourceUse {
                entity: EntityKey::Requirement(r.id.to_string()),
                keys: vec!["source".to_owned()],
                target: Target::requirement(r.id.as_str(), Some("source")),
                source: source.as_str().into(),
                item: None,
                datasheet: false,
            });
        }
    }
    for item in design.catalog.values() {
        let id = item.id.as_str();
        let entity = EntityKey::Catalog(item.id.clone());
        let whole = Target::Catalog {
            id: item.id.to_string(),
            attr: None,
        };
        for (key, field) in [("source", &item.source), ("datasheet", &item.datasheet)] {
            if let Some(source) = field.as_deref() {
                out.push(SourceUse {
                    entity: entity.clone(),
                    keys: vec![key.to_owned()],
                    target: whole.clone(),
                    source: source.into(),
                    item: Some(id),
                    datasheet: key == "datasheet",
                });
            }
        }
        for (attr, v) in &item.attr {
            let target = |state: Option<&str>| Target::Catalog {
                id: item.id.to_string(),
                attr: Some(AttrPath {
                    attr: attr.to_string(),
                    state: state.map(str::to_owned),
                }),
            };
            value_uses(&mut out, &entity, attr.as_str(), v, Some(id), target);
        }
    }
    quantity_uses(design, &mut out);
    out
}

/// 網・ハーネス・マヌーバの量（`{ value, unit, from }`）の `from.source`。記録を JSON にして量の形を見つける
/// （量の欄ごとに数え上げず、`Quantity` を持つ欄が増えても漏れない）。
fn quantity_uses<'a>(design: &'a crate::Design, out: &mut Vec<SourceUse<'a>>) {
    let records = design
        .nets
        .values()
        .map(|n| {
            (
                EntityKey::Net(n.id.to_string()),
                n.id.to_string(),
                serde_json::to_value(n),
            )
        })
        .chain(design.harnesses.values().map(|h| {
            (
                EntityKey::Harness(h.id.to_string()),
                h.id.to_string(),
                serde_json::to_value(h),
            )
        }))
        .chain(design.maneuvers.values().map(|m| {
            (
                EntityKey::Maneuver(m.id.to_string()),
                m.id.to_string(),
                serde_json::to_value(m),
            )
        }));
    for (entity, id, json) in records {
        let Ok(json) = json else { continue };
        let mut found = Vec::new();
        quantity_sources(&json, &mut Vec::new(), &mut found);
        for (keys, source) in found {
            let field = keys.join(".");
            let target = match &entity {
                EntityKey::Net(_) => Target::net(&id, Some(&field)),
                EntityKey::Harness(_) => Target::harness(&id, Some(&field)),
                _ => Target::maneuver(&id, Some(&field)),
            };
            out.push(SourceUse {
                entity: entity.clone(),
                keys,
                target,
                source: source.into(),
                item: None,
                datasheet: false,
            });
        }
    }
}

/// 量の形か。`quantity_from_json` と同じ欄（`value`・`unit`・`from`）だが、JSON は非有限の数（`nan`・`inf`）を `null` にするので、
/// `value` が `null` でも量として扱う（数の妥当性は別の検査が見る。ここは出典の参照を集めるだけ）。
fn is_quantity_shape(map: &serde_json::Map<String, serde_json::Value>) -> bool {
    map.keys()
        .all(|k| matches!(k.as_str(), "value" | "unit" | "from"))
        && map
            .get("value")
            .is_some_and(|v| v.is_number() || v.is_null())
}

/// JSON の木の中の量（`{ value, unit, from: { source } }`）の `from.source` を、その場所の欄のキーの列つきで集める。
fn quantity_sources(
    v: &serde_json::Value,
    path: &mut Vec<String>,
    out: &mut Vec<(Vec<String>, String)>,
) {
    match v {
        serde_json::Value::Object(map) => {
            if is_quantity_shape(map) {
                if let Some(source) = map
                    .get("from")
                    .and_then(|f| f.get("source"))
                    .and_then(serde_json::Value::as_str)
                {
                    out.push((path.clone(), source.to_owned()));
                }
                return;
            }
            for (key, child) in map {
                path.push(key.clone());
                quantity_sources(child, path, out);
                path.pop();
            }
        }
        serde_json::Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                path.push(i.to_string());
                quantity_sources(child, path, out);
                path.pop();
            }
        }
        _ => {}
    }
}

/// 値（と状態ごとのセル）の `from.source`。`target` は状態（セルなら Some）→ 対象。
fn value_uses<'a>(
    out: &mut Vec<SourceUse<'a>>,
    entity: &EntityKey,
    attr: &str,
    value: &'a Authored<Value>,
    item: Option<&'a str>,
    target: impl Fn(Option<&str>) -> Target,
) {
    let mut push = |state: Option<&str>, from: Option<&'a crate::value::Provenance>| {
        if let Some(source) = from.and_then(|f| f.source.as_deref()) {
            out.push(SourceUse {
                entity: entity.clone(),
                keys: vec!["attr".to_owned(), attr.to_owned()],
                target: target(state),
                source: source.into(),
                item,
                datasheet: false,
            });
        }
    };
    push(None, value.from.as_ref());
    if let Value::ByState(cells) = &value.value {
        for (state, cell) in cells {
            push(Some(state.as_str()), cell.from.as_ref());
        }
    }
}

/// 参照した出典が `sources/` にあるか。
fn check_refs(ctx: &mut Ctx, uses: &[SourceUse]) {
    for u in uses {
        if ctx.design.sources.contains_key(u.source.as_ref()) {
            continue;
        }
        let keys: Vec<&str> = u.keys.iter().map(String::as_str).collect();
        let shared = ctx.design.shared_catalog_of(u.source.as_ref());
        // 以前の書き方（datasheet に URL・パスを直接書く）は壊さずに警告して、出典へ移すよう促す
        if u.datasheet && shared.is_none() && is_location(u.source.as_ref()) {
            ctx.warning(
                "source.datasheet_location",
                &u.entity,
                &keys,
                Some(u.target.clone()),
                format!(
                    "datasheet holds the URL or path `{}` directly. Create a source (sources/), put the URL in its ref, and put the source ID in datasheet",
                    u.source
                ),
            );
            continue;
        }
        let message = if let Some(c) = shared {
            format!(
                "Source `{}` is not in sources/ of shared catalog `{}` (sources of a shared catalog are referenced as `<catalog name>/<ID>`)",
                u.source, c.name
            )
        } else if u.datasheet {
            format!(
                "The datasheet source `{}` is not in sources/ (put the source ID in datasheet and the URL or path in that source's ref)",
                u.source
            )
        } else {
            format!("Source `{}` is not in sources/", u.source)
        };
        ctx.error(
            "ref.source",
            &u.entity,
            &keys,
            Some(u.target.clone()),
            message,
        );
    }
}

/// 書き込めないカタログ（共有カタログ）の品が、公開できない（`distribution = "restricted"`）出典を使っていないか。
fn check_restricted(ctx: &mut Ctx, uses: &[SourceUse]) {
    let design = ctx.design;
    for u in uses {
        let Some(item) = u.item.filter(|i| design.shared_catalog_of(i).is_some()) else {
            continue;
        };
        if !design
            .sources
            .get(u.source.as_ref())
            .is_some_and(|s| s.is_restricted())
        {
            continue;
        }
        let keys: Vec<&str> = u.keys.iter().map(String::as_str).collect();
        ctx.error(
            "source.restricted",
            &u.entity,
            &keys,
            Some(u.target.clone()),
            format!(
                "Shared catalog item `{item}` uses source `{}` that cannot be published (distribution = \"restricted\")",
                u.source
            ),
        );
    }
}
