//! 質量バジェットのハーネス: 記録（`harness/<ID>.toml`）から数えた質量と、方針の暫定見積もりの**大きいほう**を 1 行として足す。
//!
//! 一部の線だけを記録しても、合計が見込みより軽くならないようにするため。全部を記録したら `allowance` を 0 にする。

use super::{Uncounted, analysis_error};
use crate::dto::{BudgetHarnessRecords, BudgetHarnessUncounted, BudgetKind};
use crate::error::Result;
use crate::units::quantity_auto;
use fune_model::Target;
use fune_model::design::{CatalogItem, Design, EntityKey, Harness};
use fune_model::display_name::name_or_id;
use fune_model::value::Value;
use fune_model::value::units::{same_dimension, to_si};
use fune_projection::MissingInputs;
use sat_analysis::budget::{BudgetItem, counted_total};

/// 線材の単位長さの質量（芯 1 本あたり）の属性と、その次元の単位。組み込みではなく、プロジェクトの `defs/attribute/` で定義する。
const LINEAR_DENSITY: &str = "linear_density";
const LINEAR_DENSITY_UNIT: &str = "kg/m";

/// 記録したハーネスから数えた質量（記録が 1 つも無ければ作らない）。
pub(super) struct Recorded {
    /// 数えられた線の合計 [kg]
    kg: f64,
    /// 線材・長さ・線密度が書かれていなくて数えられなかった線
    uncounted: Vec<BudgetHarnessUncounted>,
}

/// 合計に足すハーネスの 1 行と、その内訳。
pub(super) struct Row {
    /// 合計に足す行（成長余裕 0）。暫定見積もりも記録の質量も無ければ None
    pub item: Option<BudgetItem>,
    /// 暫定見積もりを使ったとき、その質量 [kg]
    pub allowance: Option<f64>,
    pub records: Option<BudgetHarnessRecords>,
}

/// 記録したハーネスの質量（長さ × 線密度 × 芯数の合計）。書かれているのに使えない値は `m` に記録して、その線を除く。
pub(super) fn recorded(design: &Design, m: &mut MissingInputs) -> Result<Option<Recorded>> {
    if design.harnesses.is_empty() {
        return Ok(None);
    }
    let mut lines = Vec::new();
    let mut uncounted = Vec::new();
    for h in design.harnesses.values() {
        match line(design, h, m) {
            Line::Counted(item) => lines.push(item),
            Line::Needs(needs) => uncounted.push(BudgetHarnessUncounted {
                harness: h.id.to_string(),
                label: name_or_id(h.label.as_deref(), h.id.as_str()),
                needs,
            }),
            Line::Unusable => {}
        }
    }
    let kg = counted_total(&lines).map_err(analysis_error)?;
    Ok(Some(Recorded { kg, uncounted }))
}

/// [`recorded`] の、使えない値があれば不足入力にする版（合計を出す集計）。
pub(super) fn require_recorded(design: &Design) -> Result<Option<Recorded>, Uncounted> {
    let mut missing = MissingInputs::new();
    let recorded = recorded(design, &mut missing)?;
    if missing.is_empty() {
        Ok(recorded)
    } else {
        Err(missing.into())
    }
}

/// 合計を出せないときの記録の内訳（合計には使っていない）。使えない値は、その合計の不足入力に入っている。
pub(super) fn unused(design: &Design) -> Result<Option<BudgetHarnessRecords>> {
    let recorded = recorded(design, &mut MissingInputs::new())?;
    Ok(recorded.map(|r| r.records(false)))
}

impl Recorded {
    fn records(self, used: bool) -> BudgetHarnessRecords {
        BudgetHarnessRecords {
            mass: quantity_auto(self.kg, BudgetKind::Mass.dimension()),
            used,
            uncounted: self.uncounted,
        }
    }
}

/// 線 1 本の数え方。
enum Line {
    Counted(BudgetItem),
    /// 書かれていない入力（`length`・`wire`・`linear_density`）
    Needs(Vec<String>),
    /// 書かれているのに使えない値がある（不足入力に記録済み）
    Unusable,
}

fn line(design: &Design, h: &Harness, missing: &mut MissingInputs) -> Line {
    let id = h.id.as_str();
    let mut m = MissingInputs::new();
    let mut needs = Vec::new();
    let length = h.length.as_ref().and_then(|q| {
        let si = usable(q.si_as("Length").ok());
        m.need(si, Target::harness(id, Some("length")), "Harness length");
        si
    });
    if h.length.is_none() {
        needs.push("length".to_owned());
    }
    // カタログ品が見つからない線材は、値が分からないだけなので `wire` が要るとみなす（参照の誤りは `check` が知らせる）
    let density = match h.wire.as_ref().and_then(|w| design.catalog.get(w)) {
        Some(wire) => match linear_density(design, wire) {
            Density::Value(v) => Some(v),
            Density::Unwritten => {
                needs.push(LINEAR_DENSITY.to_owned());
                None
            }
            Density::Unreadable => {
                m.push(
                    Target::harness(id, Some("wire")),
                    format!(
                        "`{LINEAR_DENSITY}` of the wire `{}` cannot be used",
                        wire.id
                    ),
                );
                None
            }
        },
        None => {
            let file = h.wire.as_ref().map(|w| Target::Catalog {
                id: w.to_string(),
                attr: None,
            });
            match file {
                Some(file) if design.unread_files().any(|(t, _)| *t == file) => {
                    m.push(file, "The catalog file of the wire cannot be read");
                }
                _ => needs.push("wire".to_owned()),
            }
            None
        }
    };
    let cores = h.core_count();
    if cores == 0 {
        m.push(
            Target::harness(id, Some("cores")),
            "The number of cores must be 1 or more",
        );
    }
    match (length, density) {
        _ if !m.is_empty() => {
            missing.extend(m);
            Line::Unusable
        }
        (Some(length), Some(density)) => {
            Line::Counted(BudgetItem::counted(id, length * density, cores))
        }
        _ => Line::Needs(needs),
    }
}

enum Density {
    Value(f64),
    Unwritten,
    Unreadable,
}

/// 線材の線密度 [kg/m]（公称値）。
fn linear_density(design: &Design, wire: &CatalogItem) -> Density {
    if design.is_malformed(&EntityKey::Catalog(wire.id.clone()), LINEAR_DENSITY) {
        return Density::Unreadable;
    }
    let Some(written) = wire.attr.get(LINEAR_DENSITY) else {
        return Density::Unwritten;
    };
    let si = match &written.value {
        Value::Scalar(s) if same_dimension(&s.unit, LINEAR_DENSITY_UNIT) == Ok(true) => {
            to_si(s.value, &s.unit).ok()
        }
        _ => None,
    };
    usable(si).map_or(Density::Unreadable, Density::Value)
}

/// 長さと線密度に使える値（有限で 0 以上）。
fn usable(si: Option<f64>) -> Option<f64> {
    si.filter(|v| v.is_finite() && *v >= 0.0)
}

/// 合計に足すハーネスの行: 記録の質量と、成長余裕前の部品質量に方針の割合を掛けた暫定見積もりの大きいほう。
pub(super) fn row(
    design: &Design,
    parts: &[BudgetItem],
    recorded: Option<Recorded>,
) -> Result<Row> {
    let fraction = design.budget.policy.harness.allowance;
    let bare = counted_total(parts).map_err(analysis_error)?;
    let estimate = bare * fraction;
    let kg = recorded.as_ref().map_or(0.0, |r| r.kg);
    let allowance = (estimate > kg).then_some(estimate);
    let mass = estimate.max(kg);
    Ok(Row {
        item: (mass > 0.0).then(|| BudgetItem::counted("Harness", mass, 1)),
        allowance,
        records: recorded.map(|r| r.records(kg > 0.0 && allowance.is_none())),
    })
}

/// 読めなければ合計を出せないファイル: 読めなかったハーネスの記録と、記録が使う線材のカタログ品。
pub(super) fn files(design: &Design) -> Vec<Target> {
    let records = design
        .unread_files()
        .map(|(file, _)| file)
        .filter(|t| matches!(t, Target::Harness { .. }))
        .cloned();
    let wires = design
        .harnesses
        .values()
        .filter_map(|h| h.wire.as_ref())
        .map(|w| Target::Catalog {
            id: w.to_string(),
            attr: None,
        });
    records.chain(wires).collect()
}
