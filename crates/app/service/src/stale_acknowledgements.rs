//! 古くなった承知（`acknowledged.stale`）の診断（`Snapshot::of` が診断に足す。`analysis` に依存しない葉のモジュール: 依存すると workspace と循環する）。承知済みの組（`analysis/structure.toml` の `[[acknowledged]]`）が、今のどの所見にも当たらないとき、
//! `fune check` が警告で知らせる（形状を変えて重ならなくなった組の承知が残るのを防ぐ）。
//!
//! **所見は解析を回さないと分からない**ので、モデルの検査（`fune_model::check`。解析に依存できない）ではなく、`structure.interference` と
//! `structure.cone_clearance` の両方を見られるここで調べる（`Snapshot::of` が診断に足す）。形態を指した承知は、その形態の所見だけと比べ、
//! 形態を指さない承知は、基準の配置とすべての形態のどれかの所見に当たればよい（形態ごとに所見は違うので、1 つの配置だけで古いとは言えない）。
//! 解析が回せない（寸法が足りないなど）配置しか比べられない承知は、古いとは言わない。関節を走査できず（`unswept_joints`）所見が出そろっていない
//! 配置も同じで、出た組には当たるが、組が出ないことを古い根拠にはしない。

use fune_model::design::{AcknowledgedFinding, AnalysisSystem, Design, FindingKind};
use fune_model::resolve::Resolved;
use fune_model::{Diagnostic, Target};
use fune_projection::{Context, project_json_with_configuration};
use sat_analysis::spec::Analysis;
use sat_analysis::structure::{
    ConeClearance, ConeClearanceOutput, Interference, InterferenceOutput,
};
use std::collections::{BTreeMap, BTreeSet};

/// 配置 1 つ（`None` は解析が既定で選ぶ配置、`Some` は形態を明示）で出た所見（種類ごとの組の並び。解析が回らなかった種類は入れない）。
type Found = BTreeMap<FindingKind, Vec<(String, String)>>;

/// 配置 1 つの結果: 所見と、縁の接触になった組（所見ではないが、その組の承知が要らなくなった理由として使う）。
struct Placed<'a> {
    placement: Option<&'a str>,
    found: Found,
    edge_contacts: Vec<(String, String)>,
    /// 一部の関節を走査できず、所見が出そろっていない種類（出た組には当たるが、当たらないことは古い根拠にならない）
    incomplete: BTreeSet<FindingKind>,
}

/// 古い承知の警告（承知が無ければ空。解析も回さない）。
pub fn stale(design: &Design, resolved: &Resolved) -> Vec<Diagnostic> {
    let Some(structure) = &design.analysis.structure else {
        return Vec::new();
    };
    if structure.acknowledged.is_empty() {
        return Vec::new();
    }
    let Ok(ctx) = Context::new(design, resolved, None) else {
        return Vec::new();
    };
    let placements: Vec<Option<&str>> = std::iter::once(None)
        .chain(design.configurations.keys().map(|k| Some(k.as_str())))
        .collect();
    // 配置 → 出た所見（解析が回らなかった種類は入れない。どちらも回らなかった配置も、比べきれない印として残す）
    let found: Vec<Placed<'_>> = placements.iter().map(|p| findings(&ctx, *p)).collect();
    structure
        .acknowledged
        .iter()
        .enumerate()
        .filter(|(_, a)| is_stale(a, &found))
        .map(|(i, a)| diagnostic(design, i, a, is_edge_contact(a, &found)))
        .collect()
}

/// 承知が、比べられる配置のどれかの所見に当たらないか（比べられる配置が無ければ偽）。
/// 形態を指さない承知は、効く配置のすべてでその種類の解析が回ったときだけ「当たらない」と言える
/// （回らなかった配置にだけ所見があるかもしれないので、撤回を勧めない）。
fn is_stale(a: &AcknowledgedFinding, found: &[Placed<'_>]) -> bool {
    let mut comparable = false;
    let mut incomplete = false;
    for p in found {
        // 形態を指した承知は、その形態を明示して回した配置とだけ比べる。指さない承知はすべての配置と比べる
        if a.configuration.is_some() && a.configuration.as_deref() != p.placement {
            continue;
        }
        // その種類の解析が回らなかった配置（片方の解析だけ失敗した）では、その種類の承知を比べられない
        let Some(pairs) = p.found.get(&a.finding) else {
            incomplete = true;
            continue;
        };
        if pairs.iter().any(|(x, y)| a.same_pair(a.finding, x, y)) {
            return false;
        }
        // 関節を走査できず所見が出そろっていない配置は、回らなかった配置と同じく比べきれない（組が出ないことを古い根拠にしない）
        if p.incomplete.contains(&a.finding) {
            incomplete = true;
            continue;
        }
        comparable = true;
    }
    comparable && !incomplete
}

/// 古い承知の組が、比べられる配置のどれかで縁の接触になっているか（干渉の承知だけ。縁の接触は重なりではないので承知が要らない）。
fn is_edge_contact(a: &AcknowledgedFinding, found: &[Placed<'_>]) -> bool {
    a.finding == FindingKind::Interference
        && found
            .iter()
            .filter(|p| a.configuration.is_none() || a.configuration.as_deref() == p.placement)
            .any(|p| {
                p.edge_contacts
                    .iter()
                    .any(|(x, y)| a.same_pair(a.finding, x, y))
            })
}

/// 配置 `placement` で 2 つの解析を回し、出た所見を集める（回らなかった種類の所見は入れない）。
fn findings<'a>(ctx: &Context<'_>, placement: Option<&'a str>) -> Placed<'a> {
    let mut out = Found::new();
    let mut edge_contacts = Vec::new();
    let mut incomplete = BTreeSet::new();
    if let Some(o) = run::<Interference, InterferenceOutput>(ctx, placement) {
        let pairs = out.entry(FindingKind::Interference).or_default();
        pairs.extend(o.overlaps.into_iter().map(|p| (p.first, p.second)));
        // 関節の可動範囲だけで重なる組も、生きている所見（承知は範囲でも効く）
        pairs.extend(o.joint_overlaps.into_iter().map(|p| (p.first, p.second)));
        edge_contacts.extend(o.edge_contacts.into_iter().map(|e| (e.first, e.second)));
    }
    if let Some(o) = run::<ConeClearance, ConeClearanceOutput>(ctx, placement) {
        if !o.unswept_joints.is_empty() {
            incomplete.insert(FindingKind::ConeClearance);
        }
        out.entry(FindingKind::ConeClearance)
            .or_default()
            .extend(o.cones.into_iter().flat_map(|c| {
                let id = c.id;
                c.obstructions
                    .into_iter()
                    .map(move |x| (id.clone(), x.part))
            }));
        // 関節の可動範囲だけで円錐に入る部品も、生きている所見（承知は範囲でも効く）
        out.entry(FindingKind::ConeClearance).or_default().extend(
            o.joint_obstructions
                .into_iter()
                .map(|x| (x.carrier, x.part)),
        );
    }
    Placed {
        placement,
        found: out,
        edge_contacts,
        incomplete,
    }
}

/// 解析 `A` を配置 `placement` で回して型付きの出力にする（入力が足りない・解析が失敗するときは None）。
fn run<'a, A: Analysis, O: serde::de::DeserializeOwned>(
    ctx: &Context<'a>,
    placement: Option<&'a str>,
) -> Option<O> {
    let input = project_json_with_configuration(A::ID, ctx, placement)
        .0
        .ok()?;
    let output = sat_analysis::catalog::run_json(A::ID, input).ok()?;
    serde_json::from_value(output).ok()
}

/// 古い承知の警告 1 件（位置は `[[acknowledged]]` の該当の行）。
fn diagnostic(
    design: &Design,
    index: usize,
    a: &AcknowledgedFinding,
    edge_contact: bool,
) -> Diagnostic {
    let path = AnalysisSystem::Structure
        .setting_path()
        .child(&["acknowledged", &index.to_string()]);
    let scope = match &a.configuration {
        Some(c) => format!(" in configuration `{c}`"),
        None => String::new(),
    };
    // 縁の接触になった組は、規則が説明するので承知が要らない（重なりが消えた理由を添える）
    let why = if edge_contact {
        "is now an edge contact (only a thin sliver along an edge overlaps, which is not an overlap), so the acknowledgement is no longer needed"
    } else {
        "matches no current finding"
    };
    let message = format!(
        "The acknowledged {} pair `{}` / `{}` {why}{scope}. If the finding is gone for good, withdraw it with `fune acknowledged rm {} {} {}{}`",
        a.finding,
        a.first,
        a.second,
        a.finding,
        a.first,
        a.second,
        a.configuration
            .as_deref()
            .map(|c| format!(" --configuration {c}"))
            .unwrap_or_default()
    );
    let entity = fune_model::design::EntityKey::Setting(AnalysisSystem::Structure.setting_path());
    let loc = design
        .source_map
        .locate(&entity, &["acknowledged", &index.to_string()]);
    let mut d = Diagnostic::warning("acknowledged.stale", message).at(loc);
    d.target = Some(Target::from(path));
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use fune_ops::Op;
    use fune_store::{Snapshot, load};

    fn demo() -> Snapshot {
        load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
            .unwrap()
    }

    fn ack(finding: FindingKind, first: &str, second: &str, config: Option<&str>) -> Op {
        Op::Acknowledge {
            finding,
            first: first.into(),
            second: second.into(),
            configuration: config.map(str::to_owned),
            reason: "known".into(),
        }
    }

    /// 承知を足した設計の、古い承知の警告（組の文）。
    fn stale_of(ops: &[Op]) -> Vec<String> {
        let plan = fune_ops::plan(&demo(), ops).unwrap();
        let resolved = fune_model::resolve(&plan.design);
        stale(&plan.design, &resolved)
            .into_iter()
            .map(|d| {
                assert_eq!(d.code, "acknowledged.stale");
                d.message
            })
            .collect()
    }

    /// 今の所見に当たる承知は古くない。形状に当たらない組（取付の祖先と子孫など、判定されない組）は古い。
    /// 形態を指した承知は、その形態の所見だけと比べる（`SAP_PY`–`SP_PY` の重なりは基準にあり、`STOWED` には無い）。
    #[test]
    fn an_acknowledgement_that_matches_no_current_finding_is_reported() {
        use FindingKind::{ConeClearance, Interference};
        assert!(stale_of(&[]).is_empty());
        // 基準の重なり（承知は並びを問わない）・円錐の組は当たる
        let live = [
            ack(Interference, "SP_PY", "SAP_PY", None),
            ack(ConeClearance, "STT", "SP_MY", None),
            // 形態を指さない承知は、どれかの配置の所見に当たればよい（`SS_PX` の視野の `SAP_PY` は STOWED だけにある）
            ack(ConeClearance, "SS_PX", "SAP_PY", None),
        ];
        assert!(stale_of(&live).is_empty());
        // どの配置にも無い組は古い
        let none = stale_of(&[ack(Interference, "CAM", "RW_X", None)]);
        assert_eq!(none.len(), 1);
        assert!(
            none[0].contains("`CAM` / `RW_X`") && none[0].contains("matches no current finding")
        );
        // 円錐は順がある: 担い手と部品を入れ替えると当たらない
        assert_eq!(
            stale_of(&[ack(ConeClearance, "SP_MY", "STT", None)]).len(),
            1
        );
        // 形態を指した承知: その形態に所見が無い組は古い（`SAP_PY`–`SP_PY` は、STOWED でも関節の可動範囲の走査で重なるので古くない）。
        // 基準の重なりを指すだけの承知は古くない
        assert!(stale_of(&[ack(Interference, "SP_PY", "SAP_PY", Some("STOWED"))]).is_empty());
        let stowed = stale_of(&[ack(Interference, "CAM", "RW_X", Some("STOWED"))]);
        assert_eq!(stowed.len(), 1);
        assert!(
            stowed[0].contains("in configuration `STOWED`")
                && stowed[0].contains("--configuration STOWED")
        );
        assert!(stale_of(&[ack(Interference, "SP_PX", "SS_PX", Some("STOWED"))]).is_empty());
    }

    /// 縁の接触になった組（隣り合うパネルの角）の承知は、古いとして知らせ、縁の接触であることを添える（重なりではないので承知が要らない）。
    /// 組の並びは問わない。重なりのままの組（`SAP_PY`–`SP_PY`）の承知には添えない。
    #[test]
    fn an_acknowledged_edge_contact_is_reported_as_no_longer_needed() {
        use FindingKind::Interference;
        let edge = stale_of(&[ack(Interference, "PANEL_PX", "PANEL_PY", None)]);
        assert_eq!(edge.len(), 1);
        assert!(
            edge[0].contains("is now an edge contact")
                && edge[0].contains("`PANEL_PX` / `PANEL_PY`")
        );
        assert!(
            stale_of(&[ack(Interference, "PANEL_PY", "PANEL_PX", None)])[0]
                .contains("edge contact")
        );
        // どの組にも当たらない承知には、縁の接触とは書かない
        let none = stale_of(&[ack(Interference, "CAM", "RW_X", None)]);
        assert!(!none[0].contains("edge contact"));
    }

    /// 片方の解析（干渉か円錐）だけ回らなかった配置では、回らなかった種類の承知を古いと言わない
    /// （回った種類の承知は、今までどおり所見と比べる）。比べられる配置が無ければ古いとは言わない。
    #[test]
    fn an_analysis_that_did_not_run_does_not_make_its_acknowledgements_stale() {
        use FindingKind::{ConeClearance, Interference};
        let ack = |finding| AcknowledgedFinding {
            finding,
            first: "A".into(),
            second: "B".into(),
            configuration: None,
            reason: "known".into(),
        };
        // 円錐の解析だけ回った配置（干渉は回らなかった）
        let only_cone = Placed {
            placement: None,
            found: Found::from([(ConeClearance, Vec::new())]),
            edge_contacts: Vec::new(),
            incomplete: BTreeSet::new(),
        };
        let found = [only_cone];
        assert!(!is_stale(&ack(Interference), &found));
        assert!(is_stale(&ack(ConeClearance), &found));
        // 干渉の解析だけ回った配置
        let only_interference = Placed {
            placement: None,
            found: Found::from([(Interference, Vec::new())]),
            edge_contacts: Vec::new(),
            incomplete: BTreeSet::new(),
        };
        let found = [only_interference];
        assert!(is_stale(&ack(Interference), &found));
        assert!(!is_stale(&ack(ConeClearance), &found));
    }

    /// 関節を走査できず所見が出そろっていない配置では、組が出ないことを承知が古い根拠にしない（取り下げの案内を出さない）。
    /// 出た組には当たるので、出た組の承知は古くない。ほかに比べられる（出そろった）配置で組が出なくても、古いとは言わない。
    #[test]
    fn an_incomplete_placement_is_not_evidence_that_an_acknowledgement_is_stale() {
        use FindingKind::ConeClearance;
        let ack = |first: &str, second: &str| AcknowledgedFinding {
            finding: ConeClearance,
            first: first.into(),
            second: second.into(),
            configuration: None,
            reason: "known".into(),
        };
        let partial = |pairs: Vec<(String, String)>| Placed {
            placement: None,
            found: Found::from([(ConeClearance, pairs)]),
            edge_contacts: Vec::new(),
            incomplete: BTreeSet::from([ConeClearance]),
        };
        // 組が出ない承知: 走査できなかった配置しかなければ、古いとは言わない
        assert!(!is_stale(&ack("A", "B"), &[partial(Vec::new())]));
        // 出た組の承知は古くない
        assert!(!is_stale(
            &ack("A", "B"),
            &[partial(vec![("A".into(), "B".into())])]
        ));
        // 出そろった別の配置で組が出なくても、走査しきれない配置にだけ組があるかもしれないので、古いとは言わない
        let complete = Placed {
            placement: Some("STOWED"),
            found: Found::from([(ConeClearance, Vec::new())]),
            edge_contacts: Vec::new(),
            incomplete: BTreeSet::new(),
        };
        assert!(!is_stale(&ack("A", "B"), &[partial(Vec::new()), complete]));
    }

    /// 形態を指さない承知は、効くすべての配置でその種類の解析が回ったときだけ古いと言える。
    /// 基準で円錐の解析が回らず（走査の検証の失敗など）、ほかの配置の所見に当たらないだけなら、撤回を勧めない。
    #[test]
    fn a_failed_baseline_analysis_does_not_make_an_acknowledgement_stale() {
        use FindingKind::ConeClearance;
        let ack = AcknowledgedFinding {
            finding: ConeClearance,
            first: "A".into(),
            second: "B".into(),
            configuration: None,
            reason: "known".into(),
        };
        let failed_base = Placed {
            placement: None,
            found: Found::new(),
            edge_contacts: Vec::new(),
            incomplete: BTreeSet::new(),
        };
        let stowed = Placed {
            placement: Some("STOWED"),
            found: Found::from([(ConeClearance, Vec::new())]),
            edge_contacts: Vec::new(),
            incomplete: BTreeSet::new(),
        };
        assert!(!is_stale(&ack, &[failed_base, stowed]));
    }
}
