//! 削除の方針の表: 「まだ参照されているレコードは消さず、参照元を挙げて拒む」。**どの削除がどの文で拒まれるかはここだけ**
//! （Op の解釈は [`refuse`] に [`Removal`] を渡して呼ぶ）。参照元の索引は model の `Design::references`（[`RefSite`]）。
//!
//! 表（[`Removal::policy`]）が決めるのは、種類の名前・引く参照先（[`Removal::referent`]）・参照元の文の型（[`Rule`]）。
//!
//! | 文の型 | 削除 | 文 |
//! |---|---|---|
//! | `Listed` | 解析ケース・フェーズ・モード・形態・出典・マヌーバ | 「X `id` cannot be removed: referred to by <種類ごとの参照元>. Change those first」 |
//! | `CheckKeys` | 部品・地上局・回線・熱の節点 | 要求の判定のキー（`verify.check`）が名指していれば拒む |
//! | `Definition` | 属性・種別 | 部品・カタログ品・種別が使っていれば拒む |
//! | `CatalogItems` | 共有カタログの出所 | その品を部品・ハーネス・打ち上げの選択が使っていれば拒む |
//!
//! **表の外**（削除の振る舞いが違うか、参照元が索引の外にあるもの）:
//! - 地上局の `stations`（通信の解析の設定）への参照の拒否は `ground`（設定のキーの名前と直し方を文にする。判定のキーの拒否だけが表）。
//! - カタログ品の削除は `catalog`（参照元は索引ではなく `Design::catalog_users` の文字列で、`Referent` を持たない）。
//!   ローカルのカタログの出所を外すときの「品が残っている」拒否は `catalog_source`（参照元でなく品の数）。
//! - 部品・ネット・グループ・ハーネス・要求・地上局・回線の削除は、参照を拒む代わりに刈り込む・つなぎ直す・次の検査に任せる
//!   （部品とネットの参照の刈り込みは `store::write::refs::forget`、残る参照は計画の最後の検査 `ref.*` が拒む）。
//!   表にあるのは、そのうち要求の判定のキーの拒否だけ（キーは書き換えられない）。
//! - マヌーバの `after` は削除のときにつなぎ直す（`records`）ので、表の `ignore` で除く。
//! - 熱の節点を消す設定の書き込みは `settings`（設定の書き込みであって削除の Op ではない。拒否は表の `ThermalNode`）。

use crate::error::OpError;
use fune_model::Design;
use fune_model::design::{RefSite, Referent};

/// 参照元 1 つの呼び名（`(場所の説明, 参照元のエンティティの ID)`）。ID が無い場所（設定のキーなど）は `None`。
/// 説明が同じ参照元は 1 つにまとめて ID を並べる。
fn describe(site: &RefSite) -> Option<(&'static str, Option<&str>)> {
    Some(match site {
        RefSite::CaseMode { case } => ("`mode` of case(s)", Some(case)),
        RefSite::CasePhase { case } => ("`phase` of case(s)", Some(case)),
        RefSite::CommonDefaultCase => ("`default_case` in analysis/common.toml", None),
        RefSite::RequirementCase { requirement } => {
            ("`quantify.cases` of requirement(s)", Some(requirement))
        }
        RefSite::RequirementSource { requirement } => {
            ("`source` of requirement(s)", Some(requirement))
        }
        RefSite::PowerModeShare => ("`mode_share` in analysis/power.toml", None),
        RefSite::PowerSequence { .. } => ("`[[sequence]]` in analysis/power.toml", None),
        RefSite::PowerNamedSequence { sequence, .. } => (
            "named power sequence(s) in analysis/power.toml",
            Some(sequence),
        ),
        RefSite::PowerBaseMode => ("`base_mode` in analysis/power.toml", None),
        RefSite::AttitudeLaw => ("`[law]` in analysis/aocs.toml", None),
        RefSite::ThermalCaseMode { case } => ("`mode` of thermal case(s)", Some(case)),
        RefSite::ManeuverMode { maneuver } => ("`constraints.mode` of maneuver(s)", Some(maneuver)),
        RefSite::PhaseMode { phase } => ("`modes` of phase(s)", Some(phase)),
        RefSite::PhaseLaw { phase } => ("`[law]` of phase(s)", Some(phase)),
        RefSite::PhaseConfiguration { phase } => ("`configuration` of phase(s)", Some(phase)),
        RefSite::PhaseOrbitManeuver { phase } => ("`[orbit].maneuver` of phase(s)", Some(phase)),
        RefSite::LaunchConfiguration => ("`configuration` in conditions/launch.toml", None),
        RefSite::AcknowledgedConfiguration { .. } => {
            ("`[[acknowledged]]` in analysis/structure.toml", None)
        }
        RefSite::OrbitManeuver => ("`maneuver` in conditions/orbit.toml", None),
        RefSite::PartValueSource { part, .. } => ("attribute value sources of part(s)", Some(part)),
        RefSite::CatalogValueSource { item, .. } => {
            ("attribute value sources of catalog item(s)", Some(item))
        }
        RefSite::CatalogItemSource { item } => ("`source` of catalog item(s)", Some(item)),
        RefSite::CatalogItemDatasheet { item } => ("`datasheet` of catalog item(s)", Some(item)),
        _ => return None,
    })
}

/// `sites` のうち呼び名のあるものを、種類ごと（初めて現れた順）・ID ごと（重複なし）にまとめた文。無ければ `None`。
fn referrers_text(sites: &[RefSite]) -> Option<String> {
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for (label, id) in sites.iter().filter_map(describe) {
        let at = match groups.iter().position(|(l, _)| *l == label) {
            Some(at) => at,
            None => {
                groups.push((label, Vec::new()));
                groups.len() - 1
            }
        };
        if let Some(id) = id
            && !groups[at].1.contains(&id)
        {
            groups[at].1.push(id);
        }
    }
    if groups.is_empty() {
        return None;
    }
    let parts: Vec<String> = groups
        .iter()
        .map(|(label, ids)| {
            if ids.is_empty() {
                (*label).to_string()
            } else {
                format!("{label} {}", ids.join(", "))
            }
        })
        .collect();
    Some(parts.join("; "))
}

/// 削除を方針で拒めるレコードの種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Removal {
    Case,
    Phase,
    Mode,
    Configuration,
    Source,
    Maneuver,
    Attribute,
    Kind,
    CatalogSource,
    Part,
    Station,
    Link,
    ThermalNode,
}

/// 参照元の文の型（文は型ごとに 1 つ）。
enum Rule {
    /// 「X `id` cannot be removed: referred to by <種類ごとの参照元>. Change those first」。`ignore` は削除のときに
    /// つなぎ直せる（なので拒まない）参照元。
    Listed { ignore: fn(&RefSite) -> bool },
    /// 要求の判定のキーが名指していれば拒む。`verb` は文の動詞（`deleted`・`removed`）。
    CheckKeys { verb: &'static str },
    /// 定義（属性・種別）。部品・カタログ品・種別が使っていれば拒む。
    Definition,
    /// 共有カタログの出所。その品を部品・ハーネス・打ち上げの選択が使っていれば拒む。
    CatalogItems,
}

/// 種類の名前と文の型。
struct Policy {
    what: &'static str,
    rule: Rule,
}

impl Removal {
    /// 表: この種類の削除をどう拒むか。
    fn policy(self) -> Policy {
        let listed = |what| Policy {
            what,
            rule: Rule::Listed { ignore: |_| false },
        };
        let keys = |what, verb| Policy {
            what,
            rule: Rule::CheckKeys { verb },
        };
        match self {
            Removal::Case => listed("Analysis case"),
            Removal::Phase => listed("Phase"),
            Removal::Mode => listed("Mode"),
            Removal::Configuration => listed("Configuration"),
            Removal::Source => listed("Source"),
            Removal::Maneuver => Policy {
                what: "Maneuver",
                rule: Rule::Listed {
                    ignore: |s| matches!(s, RefSite::ManeuverAfter { .. }),
                },
            },
            Removal::Attribute => Policy {
                what: "Attribute",
                rule: Rule::Definition,
            },
            Removal::Kind => Policy {
                what: "Kind",
                rule: Rule::Definition,
            },
            Removal::CatalogSource => Policy {
                what: "Catalog",
                rule: Rule::CatalogItems,
            },
            Removal::Part => keys("Part", "deleted"),
            Removal::Station => keys("Ground station", "deleted"),
            Removal::Link => keys("Link", "deleted"),
            Removal::ThermalNode => keys("Thermal node", "removed"),
        }
    }

    /// 参照元を引く先。
    fn referent(self, id: &str) -> Referent<'_> {
        match self {
            Removal::Case => Referent::Case(id),
            Removal::Phase => Referent::Phase(id),
            Removal::Mode => Referent::Mode(id),
            Removal::Configuration => Referent::Configuration(id),
            Removal::Source => Referent::Source(id),
            Removal::Maneuver => Referent::Maneuver(id),
            Removal::Attribute => Referent::Attribute(id),
            Removal::Kind => Referent::Kind(id),
            Removal::CatalogSource => Referent::CatalogSource(id),
            Removal::Part => Referent::Part(id),
            Removal::Station => Referent::Station(id),
            Removal::Link => Referent::Link(id),
            Removal::ThermalNode => Referent::ThermalNode(id),
        }
    }
}

/// `id` の `removal` を、まだ参照されていれば参照元を挙げて拒む。
pub(super) fn refuse(design: &Design, removal: Removal, id: &str) -> Result<(), OpError> {
    let sites = design.references(removal.referent(id));
    let Policy { what, rule } = removal.policy();
    match rule {
        Rule::Listed { ignore } => {
            let sites: Vec<RefSite> = sites.into_iter().filter(|s| !ignore(s)).collect();
            refuse_listed(what, id, &sites)
        }
        Rule::CheckKeys { verb } => refuse_check_keys(what, id, &sites, verb),
        Rule::Definition => refuse_definition(what, id, &sites),
        Rule::CatalogItems => refuse_catalog_items(id, &sites),
    }
}

fn refuse_listed(what: &str, id: &str, sites: &[RefSite]) -> Result<(), OpError> {
    match referrers_text(sites) {
        None => Ok(()),
        Some(text) => Err(OpError::invalid(format!(
            "{what} `{id}` cannot be removed: referred to by {text}. Change those first"
        ))),
    }
}

fn refuse_check_keys(what: &str, id: &str, sites: &[RefSite], verb: &str) -> Result<(), OpError> {
    let ids: Vec<&str> = sites
        .iter()
        .filter_map(|s| match s {
            RefSite::RequirementCheck { requirement, .. } => Some(requirement.as_str()),
            _ => None,
        })
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    Err(OpError::invalid(format!(
        "{what} `{id}` cannot be {verb}: `verify.check` of requirement(s) {} refers to it. \
         Update or remove those requirements first",
        ids.join(", ")
    )))
}

fn refuse_definition(what: &str, id: &str, sites: &[RefSite]) -> Result<(), OpError> {
    // 自分自身を `fov_axis` にしている参照は、削除する属性のファイルとともに消えるので利用者に数えない
    let users: Vec<String> = sites
        .iter()
        .filter(|s| !matches!(s, RefSite::AttributeFovAxis { attribute } if attribute == id))
        .filter_map(definition_user)
        .collect();
    if users.is_empty() {
        return Ok(());
    }
    Err(OpError::invalid(format!(
        "{what} `{id}` is used by {} and cannot be deleted. Re-point or delete the users first",
        users.join(", ")
    )))
}

/// 定義を使っているものの呼び名（定義の索引の参照元だけ）。
fn definition_user(site: &RefSite) -> Option<String> {
    Some(match site {
        RefSite::PartKind { part } | RefSite::PartAttribute { part } => format!("part {part}"),
        RefSite::CatalogKind { item } | RefSite::CatalogAttribute { item } => {
            format!("catalog item {item}")
        }
        RefSite::KindExtends { kind } | RefSite::KindAttribute { kind } => format!("kind {kind}"),
        RefSite::AttributeFovAxis { attribute } => format!("attribute {attribute}"),
        RefSite::ToolInput { tool, .. } => format!("tool {tool}"),
        _ => return None,
    })
}

fn refuse_catalog_items(name: &str, sites: &[RefSite]) -> Result<(), OpError> {
    // 品を使っているものの呼び名（重ねない。部品は `catalog` と `candidates` の両方に書いていても 1 つ）。
    let mut users: Vec<String> = Vec::new();
    for site in sites {
        let text = match site {
            RefSite::PartCatalog { part } | RefSite::PartCandidate { part } => {
                format!("part {part}")
            }
            RefSite::HarnessWire { harness } => format!("harness {harness}"),
            RefSite::LaunchSelection { which } => format!("conditions.launch.{which}"),
            _ => continue,
        };
        if !users.contains(&text) {
            users.push(text);
        }
    }
    if users.is_empty() {
        return Ok(());
    }
    Err(OpError::invalid(format!(
        "Items of catalog `{name}` are used by {} so it cannot be removed. Re-point or delete the users first",
        users.join(", ")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_kinds_and_deduplicates_ids() {
        let sites = vec![
            RefSite::CaseMode { case: "a".into() },
            RefSite::PowerBaseMode,
            RefSite::CaseMode { case: "b".into() },
            RefSite::CaseMode { case: "a".into() },
            RefSite::PhaseMode { phase: "P".into() },
            RefSite::PhaseLaw { phase: "P".into() },
            RefSite::PowerSequence { index: 0 },
            RefSite::PowerSequence { index: 3 },
        ];
        assert_eq!(
            referrers_text(&sites).unwrap(),
            "`mode` of case(s) a, b; `base_mode` in analysis/power.toml; `modes` of phase(s) P; \
             `[law]` of phase(s) P; `[[sequence]]` in analysis/power.toml"
        );
        assert!(referrers_text(&[RefSite::ModeRow { mode: "m".into() }]).is_none());
    }
}
