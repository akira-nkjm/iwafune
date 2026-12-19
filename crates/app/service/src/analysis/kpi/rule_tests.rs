//! KPI と check の対応（`rule::rule`）の検査。sat-analysis が check のキーを変えたら、KPI が黙って判定を失わずにここで落ちる。
//!
//! 各 KPI が名指しするキー（完全一致・接頭辞）が、その解析（の系）で出せることを確かめる。
//! デモで出る check はデモの実行で（動的なキーの接頭辞も含む）、デモが出さないキー（要求や上限を置かないと出ない判定、
//! 設計が持たない手段の判定、噴射中の収支）は、解析の系のソース（テストを除く）の文字列に現れることで確かめる。

use super::rule::{CheckMatch, overview, rule};
use super::*;
use crate::Workspace;
use crate::dto::{CheckView, RunAnalysisRequest};
use serde_json::json;
use std::path::{Path, PathBuf};

fn analysis_src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib/analysis/src")
}

/// 解析 `id` の判定を出すのに、別の解析のモジュールを借りているもの（その解析のソースにもキーが現れる）。
/// 同じ系の別の解析のキーで通ってしまわないよう、ここに挙げたものだけを足す。
const BORROWED: &[(&str, &str)] = &[
    // 噴射中の収支は、電力収支の判定（DoD・周回の収支・電池切れ）をそのまま使う
    ("power.thrust_balance", "power.energy_balance"),
];

/// 解析 `id` のソース（`<系>/<名前>.rs` と `<系>/<名前>/` の下。テストと `tests` の下は除く）の全文。
/// 同じ系の別の解析のソースは入れない（別の解析が出すキーで通らないように）。借りているモジュールは [`BORROWED`]。
fn system_source(id: &str) -> String {
    fn walk(dir: &Path, out: &mut String) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "tests" {
                    walk(&path, out);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" {
                out.push_str(&std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    let mut out = String::new();
    let borrowed = BORROWED
        .iter()
        .filter(|(own, _)| *own == id)
        .map(|(_, b)| *b);
    for module in std::iter::once(id).chain(borrowed) {
        let (system, name) = module.split_once('.').unwrap();
        let file = analysis_src().join(system).join(format!("{name}.rs"));
        if file.exists() {
            out.push_str(&std::fs::read_to_string(file).unwrap());
        }
        let dir = analysis_src().join(system).join(name);
        if dir.is_dir() {
            walk(&dir, &mut out);
        }
    }
    out
}

/// 文字列がソースに現れるか（キーは `"key"`。族は sat-checkkey の書式の表にあるか）。
fn in_source(source: &str, m: CheckMatch) -> bool {
    match m {
        CheckMatch::Exact(k) => source.contains(&format!("\"{k}\"")),
        // 族のキーの書式は sat-checkkey が持つ（解析のソースには族の名前の文字列が無い）ので、書式の表にある族かで見る
        CheckMatch::Prefix(p) => sat_checkkey::is_family(p),
        _ => unreachable!("named() only handles Exact and Prefix"),
    }
}

fn emitted_by_demo(m: CheckMatch, keys: &[String]) -> bool {
    keys.iter().any(|k| m.matches(k))
}

#[test]
fn every_named_check_can_be_emitted_by_its_analysis() {
    let ws =
        Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
            .unwrap();
    let mut checked = 0;
    for info in sat_analysis::catalog::catalog() {
        let source = system_source(&info.id);
        let result =
            crate::analysis::run_analysis(&ws, &info.id, &RunAnalysisRequest::default()).unwrap();
        let emitted: Vec<String> = result.checks.into_iter().map(|c| c.key).collect();
        for key in keys(&info.id) {
            for m in rule(*key).checks.named() {
                assert!(
                    emitted_by_demo(m, &emitted) || in_source(&source, m),
                    "{key:?}: analysis {} has no check {m:?} (did the key change?)",
                    info.id
                );
                checked += 1;
            }
        }
    }
    assert!(
        checked >= 28,
        "the number of named checks dropped: {checked}"
    );
}

/// 検査の道具が効いていること: 存在しないキーは見つからない。同じ系の別の解析だけが出すキーも、この解析のものとしては見つからない。
#[test]
fn the_guard_rejects_unknown_keys() {
    let source = system_source("power.sizing");
    assert!(in_source(&source, CheckMatch::Exact("sap_margin")));
    assert!(!in_source(&source, CheckMatch::Exact("sap_margins")));
    // `dod` は電力収支の判定で、電力の寸法決めのものではない（同じ「電力」の系でも通さない）
    assert!(!in_source(&source, CheckMatch::Exact("dod")));
    assert!(in_source(
        &system_source("power.energy_balance"),
        CheckMatch::Exact("dod")
    ));
    assert!(!emitted_by_demo(
        CheckMatch::Prefix(sat_checkkey::family::RANGE_HIGH),
        &["dod".to_owned()]
    ));
}

/// 判定の対象の KPI は必ずキーを名指しする（全 check の最悪を取る KPI は無い。温度範囲の判定の数もキーで選ぶ）。
#[test]
fn judged_kpis_name_their_checks() {
    for info in sat_analysis::catalog::catalog() {
        for key in keys(&info.id) {
            let r = rule(*key);
            assert_eq!(
                r.checks.is_judged(),
                !r.checks.named().is_empty(),
                "{key:?}"
            );
        }
    }
}

fn checked(key: &str, verdict: Verdict) -> CheckView {
    CheckView {
        key: key.into(),
        label: String::new(),
        label_en: None,
        verdict,
        message: String::new(),
        message_en: None,
        at: "/checks/0".into(),
        scope: None,
        margin: None,
    }
}

/// 出力が型に戻せなくても、KPI の並びと判定は check から決まる（値は無い）。
fn verdicts_of(id: &str, checks: &[CheckView]) -> Vec<(KpiKey, Option<Verdict>)> {
    kpis(id, Some(&json!({})), checks, KpiContext::default())
        .iter()
        .map(|k| (k.key, k.verdict))
        .collect()
}

/// 電力収支: DoD の上限だけ違反なら DoD の KPI だけが違反、周回の収支だけ違反ならその逆。
#[test]
fn energy_balance_kpis_follow_their_own_check() {
    use KpiKey::{MaxDod, OrbitBalance};
    use Verdict::{Ok, Violation};
    let dod = [checked("dod", Violation), checked("energy_balance", Ok)];
    assert_eq!(
        verdicts_of("power.energy_balance", &dod),
        [(OrbitBalance, Some(Ok)), (MaxDod, Some(Violation))]
    );
    let balance = [checked("dod", Ok), checked("energy_balance", Violation)];
    assert_eq!(
        verdicts_of("power.energy_balance", &balance),
        [(OrbitBalance, Some(Violation)), (MaxDod, Some(Ok))]
    );
    // 運用（ケース・モード）ごとに同じキーの check が並ぶので、KPI は最悪を取る
    let many = [
        checked("dod", Ok),
        checked("dod", Verdict::Warning),
        checked("energy_balance", Ok),
    ];
    assert_eq!(
        verdicts_of("power.energy_balance", &many),
        [(OrbitBalance, Some(Ok)), (MaxDod, Some(Verdict::Warning))]
    );
}

/// データ送信量: 1 日の送信可能量の判定と、滞留とストレージの判定は別の KPI に付く。
#[test]
fn data_throughput_kpis_follow_their_own_check() {
    use KpiKey::{DownlinkPerDay, MaxBacklog};
    use Verdict::{Ok, Violation};
    let capacity = [
        checked("downlinks_not_counted", Ok),
        checked("capacity", Violation),
    ];
    // ストレージの判定が無い（容量を置いていない）ときは、滞留の KPI は判定を持たない
    assert_eq!(
        verdicts_of("comm.data_throughput", &capacity),
        [(DownlinkPerDay, Some(Violation)), (MaxBacklog, None)]
    );
    let storage = [checked("capacity", Ok), checked("storage", Violation)];
    assert_eq!(
        verdicts_of("comm.data_throughput", &storage),
        [(DownlinkPerDay, Some(Ok)), (MaxBacklog, Some(Violation))]
    );
}

/// 熱の判定は節点・範囲の種類・側（上限・下限）ごとに出る。最高温度の KPI は上限側、最低温度の KPI は下限側だけを見て、
/// 温度範囲でない判定には巻き込まれない。上限だけ超えても最低温度の KPI は OK のまま（逆も同じ）。
#[test]
fn thermal_kpis_look_at_their_own_side() {
    use KpiKey::{MaxHeaterDuty, MaxTemperature, MinTemperature, NodesInRange};
    use Verdict::{Ok, Violation, Warning};
    let high_only = [
        checked("range_high:BAT:operating", Violation),
        checked("range_low:BAT:operating", Ok),
        checked("other", Warning),
    ];
    assert_eq!(
        verdicts_of("thermal.steady", &high_only),
        [
            (MaxTemperature, Some(Violation)),
            (MinTemperature, Some(Ok)),
            // 温度範囲の判定の最悪（範囲でない `other` は含めない）
            (NodesInRange, Some(Violation)),
            (MaxHeaterDuty, None),
        ]
    );
    let low_only = [
        checked("range_high:BAT:operating", Ok),
        checked("range_low:BAT:operating", Warning),
        checked("range_low:CAM:storage", Ok),
    ];
    assert_eq!(
        verdicts_of("thermal.steady", &low_only),
        [
            (MaxTemperature, Some(Ok)),
            (MinTemperature, Some(Warning)),
            (NodesInRange, Some(Warning)),
            (MaxHeaterDuty, None),
        ]
    );
    // 温度範囲の判定が無ければ KPI の判定は無い
    let other = [checked("other", Violation)];
    assert_eq!(
        verdicts_of("thermal.steady", &other)[..2],
        [(MaxTemperature, None), (MinTemperature, None)]
    );
}

/// ヒータの判定（`heater:<部品>`）はヒータのデューティの KPI だけの判定で、温度範囲の KPI（最高・最低・範囲の判定）には入らない。
/// 逆に温度範囲の違反はヒータの KPI を動かさない。
#[test]
fn heater_checks_are_kept_apart_from_range_kpis() {
    use KpiKey::{MaxHeaterDuty, MaxTemperature, MinTemperature, NodesInRange};
    use Verdict::{Ok, Violation};
    let saturated = [
        checked("range_high:BAT:operating", Ok),
        checked("range_low:BAT:operating", Ok),
        checked("heater:HTR_BAT", Violation),
    ];
    assert_eq!(
        verdicts_of("thermal.steady", &saturated),
        [
            (MaxTemperature, Some(Ok)),
            (MinTemperature, Some(Ok)),
            (NodesInRange, Some(Ok)),
            (MaxHeaterDuty, Some(Violation)),
        ]
    );
    let cold = [
        checked("range_low:BAT:operating", Violation),
        checked("heater:HTR_BAT", Ok),
    ];
    let v = verdicts_of("thermal.steady", &cold);
    assert_eq!(v[2], (NodesInRange, Some(Violation)));
    assert_eq!(v[3], (MaxHeaterDuty, Some(Ok)));
}

/// 要素ごとの check（回線・センサ・取付）は接頭辞で束ねて最悪を取り、他の check には引きずられない。
#[test]
fn per_item_checks_are_gathered_by_prefix() {
    let links = [
        checked("margin:a@X", Verdict::Ok),
        checked("margin:b@X", Verdict::Violation),
    ];
    assert_eq!(
        verdicts_of("comm.link_budget", &links),
        [(KpiKey::LinkMargin, Some(Verdict::Violation))]
    );
    let unrelated = [checked("note", Verdict::Violation)];
    assert_eq!(
        verdicts_of("comm.link_budget", &unrelated),
        [(KpiKey::LinkMargin, None)]
    );
}

/// 概要のカードのフッターに添える KPI は、解析の一覧のどこかの解析が出す KPI（Web はそれらの解析も走らせて値を引く）。
/// 見出しは設計に応じて 1 つ以上ある（推進の KPI を含む）。
#[test]
fn overview_footers_are_kpis_of_some_analysis() {
    let catalog = crate::analysis::analysis_catalog().unwrap();
    let all: Vec<KpiKey> = catalog
        .iter()
        .flat_map(|e| e.kpis.iter().map(|k| k.key))
        .collect();
    let mut headlines = Vec::new();
    for entry in &catalog {
        for def in &entry.kpis {
            let Some(overview) = &def.overview else {
                continue;
            };
            headlines.push(def.key);
            for footer in &overview.footer {
                assert!(
                    all.contains(footer),
                    "{}: footer {footer:?} of {:?} is not a KPI of any analysis",
                    entry.info.id,
                    def.key
                );
            }
        }
    }
    assert!(headlines.contains(&KpiKey::DvWithMargin), "{headlines:?}");
    assert!(headlines.contains(&KpiKey::OrbitBalance), "{headlines:?}");
    // 並びは見出しごとに別（カードの順を一意に決める）で、電力収支が先頭
    let mut orders: Vec<u32> = catalog
        .iter()
        .flat_map(|e| {
            e.kpis
                .iter()
                .filter_map(|k| k.overview.as_ref().map(|o| o.order))
        })
        .collect();
    orders.sort_unstable();
    assert_eq!(
        orders,
        (0..u32::try_from(headlines.len()).unwrap()).collect::<Vec<_>>()
    );
    assert_eq!(overview(KpiKey::OrbitBalance).unwrap().order, 0);
    // 電力のバジェットを添えるのは電力収支のカードだけ
    let budgets: Vec<_> = catalog
        .iter()
        .flat_map(|e| e.kpis.iter())
        .filter_map(|k| Some((k.key, k.overview.as_ref()?.budget?)))
        .collect();
    assert_eq!(
        budgets,
        [(KpiKey::OrbitBalance, fune_model::design::BudgetKind::Power)]
    );
}
