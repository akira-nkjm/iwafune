//! 要求適合表: デモの要求（fixtures/demo-6u/requirements）の判定と、確かめられない状態、ケースごとの集約。
use fune_service::Workspace;
use fune_service::analysis::run_analysis;
use fune_service::dto::{
    AnalysisRunResult, CheckView, ComplianceReport, ComplianceRow, NotVerifiedReason,
    RunAnalysisRequest,
};
use fune_service::requirements::{compliance, fails};
use sat_analysis::spec::Verdict;
use std::path::Path;

fn demo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn row<'a>(report: &'a ComplianceReport, id: &str) -> &'a ComplianceRow {
    report.rows.iter().find(|r| r.id == id).unwrap()
}

#[test]
fn the_demo_requirement_verdicts_and_unverified_states() {
    let report = compliance(&Workspace::open(demo_root()).unwrap()).unwrap();
    let verdict = |id: &str| row(&report, id).verdict;
    assert_eq!(verdict("R_MASS"), Some(Verdict::Ok));
    assert_eq!(verdict("R_DOD"), Some(Verdict::Ok));
    assert_eq!(verdict("R_LINK_S"), Some(Verdict::Ok));
    assert_eq!(verdict("R_LIFETIME"), Some(Verdict::Ok));
    // 太陽と月は侵入せず、侵入するのは地球の縁だけ（縁の判定には上限が無く、要求は天体ごとに当たる）
    for (id, key) in [
        ("R_STT_SUN", "intrusion:STT:sun"),
        ("R_STT_MOON", "intrusion:STT:moon"),
    ] {
        let stt = row(&report, id);
        assert_eq!(stt.verdict, Some(Verdict::Ok), "{id}");
        assert_eq!(stt.check.as_ref().unwrap().key, key, "{id}");
    }
    // #472: パネルの上のセルの面積を二度数えなくなって機体が暖かくなり、冷たいケースの電池の最低温度が -1.64 → 11.6 °C（下限 0 °C）なので違反が ok になる。
    assert_eq!(verdict("R_BAT_TEMP"), Some(Verdict::Ok));
    assert_eq!(verdict("R_STORAGE"), Some(Verdict::Violation));
    // 基準を要求が持つ判定と、解析の入力を与える要求
    for id in ["R_POWER", "R_LINK_MARGIN", "R_PFD", "R_SLEW"] {
        assert_eq!(verdict(id), Some(Verdict::Ok), "{id}");
    }
    assert_eq!(
        row(&report, "R_MISSION").reason,
        Some(NotVerifiedReason::DesignInput)
    );
    // 最低固有振動数の要求は打ち上げ適合の判定（`frequency:<向き>`）を確かめ先にし、粗い有限要素のモードで判定される
    // （梁を持たないデモで確かめ先が `structure.modal_estimate` だった間は、判定が出ず「確かめていない」だった）
    for id in ["R_FREQ_AXIAL", "R_FREQ_LATERAL"] {
        assert_eq!(verdict(id), Some(Verdict::Ok), "{id}");
    }
    assert_eq!(
        row(&report, "R_DEPLOY").reason,
        Some(NotVerifiedReason::NoLink)
    );
    let thrust = row(&report, "R_THRUST_POWER");
    assert_eq!(thrust.reason, Some(NotVerifiedReason::MissingInputs));
    assert_eq!(thrust.detail.as_deref(), Some("maneuvers"));
    let s = &report.summary;
    assert_eq!(
        (s.total, s.ok, s.warning, s.violation, s.not_verified),
        (17, 13, 0, 1, 3)
    );
    assert!(fails(&report, false));
}

#[test]
fn quantified_cases_are_judged_one_by_one_and_the_worst_decides() {
    let report = compliance(&Workspace::open(demo_root()).unwrap()).unwrap();
    // 質量・データ量のバジェットは評価した合計を値として持つ
    assert_eq!(
        row(&report, "R_MASS").value.as_ref().unwrap().dimension,
        "Mass"
    );
    let storage = row(&report, "R_STORAGE");
    assert_eq!(storage.value.as_ref().unwrap().si, 432_532_224_000.0 * 2.0);
    let by_case: Vec<(Option<&str>, Option<Verdict>)> = storage
        .cases
        .iter()
        .map(|c| (c.case.as_deref(), c.verdict))
        .collect();
    assert_eq!(
        by_case,
        [
            (Some("eclipse_worst"), Some(Verdict::Ok)),
            (Some("hot_imaging"), Some(Verdict::Violation))
        ]
    );
    assert!(storage.value.as_ref().unwrap().display.contains("GB"));
    // all_cases は cases/ のすべて（ID 順）
    let dod: Vec<&str> = row(&report, "R_DOD")
        .cases
        .iter()
        .filter_map(|c| c.case.as_deref())
        .collect();
    assert_eq!(dod, ["cold_safe", "eclipse_worst", "hot_imaging"]);
}

#[test]
fn keys_that_are_not_produced_and_unknown_targets_are_not_verified() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("demo-6u");
    copy_dir(&demo_root(), &root);
    let write = |name: &str, body: &str| {
        std::fs::write(root.join("requirements").join(format!("{name}.toml")), body).unwrap();
    };
    let head = "statement = \"s\"\nquantity = \"Mass\"\nsource = \"sys_judgement\"\n[constraint]\nkind = \"at_most\"\nvalue = { value = 1.0, unit = \"kg\" }\n";
    write(
        "X_KEY",
        &format!("{head}[verify]\nanalysis = \"power.energy_balance\"\ncheck = \"no_such_key\"\n"),
    );
    write(
        "X_CASE",
        &format!("{head}[quantify]\ncases = [\"nope\"]\n[verify]\nbudget = \"mass\"\n"),
    );
    write(
        "X_WHOLE",
        &format!(
            "{head}[quantify]\ncases = [\"hot_imaging\"]\n[verify]\nanalysis = \"cdh.data_budget\"\n"
        ),
    );
    write(
        "X_NONE",
        &format!("{head}[verify]\nanalysis = \"orbit.eclipse_season\"\n"),
    );
    write(
        "X_GONE",
        &format!("{head}[verify]\nanalysis = \"power.no_such\"\n"),
    );
    let report = compliance(&Workspace::open(&root).unwrap()).unwrap();
    let key = row(&report, "X_KEY");
    assert_eq!(key.reason, Some(NotVerifiedReason::KeyNotProduced));
    assert!(
        key.detail.as_deref().unwrap().contains("dod"),
        "{:?}",
        key.detail
    );
    assert_eq!(
        row(&report, "X_CASE").reason,
        Some(NotVerifiedReason::UnknownTarget)
    );
    // キーを書かなければ解析の判定全体（データ量は撮像ケースで違反）
    assert_eq!(row(&report, "X_WHOLE").verdict, Some(Verdict::Violation));
    // 判定を出さない解析
    let none = row(&report, "X_NONE");
    assert_eq!(none.reason, Some(NotVerifiedReason::KeyNotProduced));
    assert_eq!(
        none.detail.as_deref(),
        Some("The analysis produced no checks")
    );
    assert_eq!(
        row(&report, "X_GONE").reason,
        Some(NotVerifiedReason::UnknownTarget)
    );
}

/// 基準を取る判定（`frequency:lateral`）を確かめる要求が、宣言の次元と合わず基準にならないときは、
/// 同じキーの判定が出ても（解析の既定の下限で良になる）、その要求の根拠にしない（確かめられない）。
#[test]
fn a_requirement_that_is_not_the_criterion_does_not_borrow_the_same_named_verdict() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("demo-6u");
    copy_dir(&demo_root(), &root);
    let body = "statement = \"s\"\nquantity = \"Mass\"\nsource = \"lv_icd\"\n[constraint]\nkind = \"at_least\"\nvalue = { value = 5000.0, unit = \"Hz\" }\n[verify]\nanalysis = \"structure.launch_fit\"\ncheck = \"frequency:lateral\"\n";
    std::fs::write(root.join("requirements").join("X_FREQ.toml"), body).unwrap();
    let report = compliance(&Workspace::open(&root).unwrap()).unwrap();
    let x = row(&report, "X_FREQ");
    assert_eq!(x.verdict, None, "{x:?}");
    assert_eq!(x.reason, Some(NotVerifiedReason::CriterionNotApplied));
    // 次元の合う要求は今までどおり判定される
    assert_eq!(row(&report, "R_FREQ_LATERAL").verdict, Some(Verdict::Ok));
}

/// 軸なしの `frequency`（`frequency:lateral` と `frequency:axial` の族）を確かめる要求も、宣言の次元と合わなければ基準にならず、
/// 確かめられない。次元の合う要求は基準になる（PR #748）。
#[test]
fn an_axis_less_frequency_requirement_is_checked_against_the_declared_dimension() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("demo-6u");
    copy_dir(&demo_root(), &root);
    let write = |name: &str, quantity: &str, unit: &str| {
        let body = format!(
            "statement = \"s\"\nquantity = \"{quantity}\"\nsource = \"lv_icd\"\n[constraint]\nkind = \"at_least\"\nvalue = {{ value = 5000.0, unit = \"{unit}\" }}\n[verify]\nanalysis = \"structure.launch_fit\"\ncheck = \"frequency\"\n"
        );
        std::fs::write(root.join("requirements").join(format!("{name}.toml")), body).unwrap();
    };
    write("X_FAM_BAD", "Mass", "kg");
    let report = compliance(&Workspace::open(&root).unwrap()).unwrap();
    let bad = row(&report, "X_FAM_BAD");
    assert_eq!(bad.verdict, None, "{bad:?}");
    assert_eq!(bad.reason, Some(NotVerifiedReason::CriterionNotApplied));
    std::fs::remove_file(root.join("requirements").join("X_FAM_BAD.toml")).unwrap();
    write("X_FAM_OK", "Frequency", "Hz");
    let report = compliance(&Workspace::open(&root).unwrap()).unwrap();
    let ok = row(&report, "X_FAM_OK");
    assert_ne!(
        ok.reason,
        Some(NotVerifiedReason::CriterionNotApplied),
        "{ok:?}"
    );
    assert!(ok.verdict.is_some(), "{ok:?}");
}

/// 同じ基準（質量の上限）に要求が複数あれば、バジェットは最も厳しい上限を使うが、各要求の行は**その要求自身の制約**で判定する。
/// 緩い要求は、厳しい要求が違反でも満たされる。
#[test]
fn each_row_is_judged_against_its_own_constraint_when_limits_overlap() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("demo-6u");
    copy_dir(&demo_root(), &root);
    let write = |name: &str, kg: f64| {
        let body = format!(
            "statement = \"s\"\nquantity = \"Mass\"\nsource = \"sys_judgement\"\n[constraint]\nkind = \"at_most\"\nvalue = {{ value = {kg}, unit = \"kg\" }}\n[verify]\nbudget = \"mass\"\n"
        );
        std::fs::write(root.join("requirements").join(format!("{name}.toml")), body).unwrap();
    };
    write("X_TIGHT", 1.0);
    write("X_LOOSE", 20.0);
    let ws = Workspace::open(&root).unwrap();
    // 質量のバジェットの上限は最も厳しい 1 kg
    let view = fune_service::budget::budget(
        &ws,
        fune_service::dto::BudgetKind::Mass,
        &fune_service::dto::BudgetRequest::default(),
    )
    .unwrap();
    assert_eq!(view.limit.as_ref().map(|q| q.si), Some(1.0));
    assert_eq!(view.limit_requirement.as_deref(), Some("X_TIGHT"));
    assert_eq!(view.verdict, Some(Verdict::Violation));
    // 適合表の行はそれぞれ自分の制約で判定する
    let report = compliance(&ws).unwrap();
    let verdict = |id: &str| row(&report, id).verdict;
    assert_eq!(verdict("X_TIGHT"), Some(Verdict::Violation));
    assert_eq!(verdict("R_MASS"), Some(Verdict::Ok));
    assert_eq!(verdict("X_LOOSE"), Some(Verdict::Ok));
}

/// 解析を実行して、キーの族（`key_covers`）に当たる判定のうち余裕が最も小さいものを返す（適合表を介さない期待値）。
fn tightest(ws: &Workspace, id: &str, case: Option<&str>, family: &str) -> CheckView {
    let req = RunAnalysisRequest {
        case: case.map(str::to_owned),
        ..RunAnalysisRequest::default()
    };
    let result: AnalysisRunResult = run_analysis(ws, id, &req).unwrap();
    let hits: Vec<CheckView> = result
        .checks
        .into_iter()
        .filter(|c| fune_model::design::key_covers(family, &c.key))
        .collect();
    hits.into_iter()
        .filter(|c| c.margin.is_some())
        .min_by(|a, b| a.margin.unwrap().total_cmp(&b.margin.unwrap()))
        .unwrap()
}

/// 全回線の余裕の要求は、`comm.link_budget` が出した余裕の最小の回線の文を出す（最初の回線ではない）。
#[test]
fn the_link_margin_row_shows_the_tightest_link() {
    let ws = Workspace::open(demo_root()).unwrap();
    let report = compliance(&ws).unwrap();
    let expected = tightest(&ws, "comm.link_budget", None, "margin");
    let row = row(&report, "R_LINK_MARGIN");
    assert_eq!(row.check.as_ref().unwrap().key, expected.key);
    assert_eq!(row.margin, expected.margin);
    assert_eq!(row.message.as_deref(), Some(expected.message.as_str()));
    // 回線の余裕に差があって初めて、最初の判定との区別になる
    let all: Vec<f64> = run_analysis(&ws, "comm.link_budget", &RunAnalysisRequest::default())
        .unwrap()
        .checks
        .iter()
        .filter(|c| fune_model::design::key_covers("margin", &c.key))
        .filter_map(|c| c.margin)
        .collect();
    assert!(all.len() > 1 && all.iter().any(|m| *m > expected.margin.unwrap()));
    // 1 つの回線だけを名指す要求は、その回線の文
    let s_down = tightest(&ws, "comm.link_budget", None, "margin:s_down@TOKYO_GS");
    assert_eq!(
        row_check_key(&report, "R_LINK_S"),
        Some(s_down.key.as_str())
    );
}

fn row_check_key<'a>(report: &'a ComplianceReport, id: &str) -> Option<&'a str> {
    row(report, id).check.as_ref().map(|c| c.key.as_str())
}

/// すべてのケースで成り立つ要求は、解析が出した余裕の最も小さい（DoD が最も深い）ケースの文を出し、そのケースを名指す。
#[test]
fn the_dod_row_shows_the_deepest_case() {
    let ws = Workspace::open(demo_root()).unwrap();
    let report = compliance(&ws).unwrap();
    let r = row(&report, "R_DOD");
    let per_case: Vec<(String, CheckView)> = r
        .cases
        .iter()
        .map(|c| {
            let case = c.case.clone().unwrap();
            let tight = tightest(&ws, "power.energy_balance", Some(&case), "dod");
            (case, tight)
        })
        .collect();
    let (deepest, check) = per_case
        .iter()
        .min_by(|a, b| a.1.margin.unwrap().total_cmp(&b.1.margin.unwrap()))
        .unwrap();
    assert!(per_case.iter().any(|(_, c)| c.margin != check.margin));
    assert_eq!(r.decisive_case.as_deref(), Some(deepest.as_str()));
    assert_eq!(r.message.as_deref(), Some(check.message.as_str()));
    let flagged: Vec<&str> = r
        .cases
        .iter()
        .filter(|c| c.decisive)
        .filter_map(|c| c.case.as_deref())
        .collect();
    assert_eq!(flagged, [deepest.as_str()]);
}

/// バジェットの行も、行の値を決めたケースを名指す（違反のケースが決める）。判定の件数は変わらない。
#[test]
fn a_budget_row_names_the_deciding_case() {
    let report = compliance(&Workspace::open(demo_root()).unwrap()).unwrap();
    let storage = row(&report, "R_STORAGE");
    assert_eq!(storage.decisive_case.as_deref(), Some("hot_imaging"));
    assert!(storage.check.is_none());
    assert!(storage.margin.is_some_and(|m| m < 0.0));
}

/// 配分の行の単位が質量と合わなくても、要求が持つ上限との比較（要求レベルの違反）は止めない。
/// 直接のバジェットは入力の誤りのまま（行を直すまで出さない）。
#[test]
fn an_invalid_allocation_row_does_not_hide_a_requirement_violation() {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&demo_root(), tmp.path());
    let allocation = tmp.path().join("budget/allocation.toml");
    let text = std::fs::read_to_string(&allocation).unwrap();
    let text = text.replacen(
        "{ value = 1.6, unit = \"kg\" }",
        "{ value = 1.6, unit = \"V\" }",
        1,
    );
    std::fs::write(&allocation, text).unwrap();
    let requirement = tmp.path().join("requirements/R_MASS.toml");
    let text = std::fs::read_to_string(&requirement).unwrap();
    std::fs::write(&requirement, text.replace("value = 12.0", "value = 0.5")).unwrap();
    let ws = Workspace::open(tmp.path()).unwrap();

    let report = compliance(&ws).unwrap();
    let mass = row(&report, "R_MASS");
    assert_eq!(mass.verdict, Some(Verdict::Violation), "{mass:?}");
    assert!(fails(&report, false));
    // 判定は続けても、読めなかった配分の行の誤りは捨てない
    let detail = mass.detail.as_deref().unwrap_or_default();
    assert!(detail.contains("Allocation rows not read"), "{mass:?}");

    let direct = fune_service::budget::budget(
        &ws,
        fune_service::dto::BudgetKind::Mass,
        &fune_service::dto::BudgetRequest::default(),
    );
    assert!(direct.is_err(), "the direct budget keeps the input error");
}

/// 未計上の部品で未検証に戻るときも、読めなかった配分の行の誤りは捨てない（未計上の部品の説明と並べる）。
#[test]
fn an_invalid_allocation_row_is_reported_when_the_budget_is_not_verified() {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&demo_root(), tmp.path());
    let allocation = tmp.path().join("budget/allocation.toml");
    let text = std::fs::read_to_string(&allocation).unwrap();
    let text = text.replacen(
        "{ value = 1.6, unit = \"kg\" }",
        "{ value = 1.6, unit = \"V\" }",
        1,
    );
    std::fs::write(&allocation, text).unwrap();
    // 質量の無い部品を作る（合計は上限の内のまま、未計上の部品が残る）
    let panel = tmp.path().join("parts/structure/PANEL_PZ.toml");
    let text = std::fs::read_to_string(&panel).unwrap();
    let start = text.find("[attr.mass]").unwrap();
    std::fs::write(&panel, &text[..start]).unwrap();
    let ws = Workspace::open(tmp.path()).unwrap();

    let report = compliance(&ws).unwrap();
    let mass = row(&report, "R_MASS");
    assert_eq!(mass.verdict, None, "{mass:?}");
    let detail = mass.detail.as_deref().unwrap_or_default();
    assert!(detail.contains("PANEL_PZ"), "{mass:?}");
    assert!(detail.contains("Allocation rows not read"), "{mass:?}");
}

/// 読めない消費電力の部品があって合計が出なくても、読めた部品だけで上限を超えていれば違反のまま（終了コード 1）。
/// 超えていなければ、良とも違反とも言わず未検証にする。どちらも読めない部品を名指しする。
/// 単位が読めない値も、形が誤っていて読み込みが除いた値（#827）も同じ。
#[test]
fn an_unreadable_power_does_not_hide_a_known_violation() {
    let judge = |unreadable: &str, limit: &str| {
        let tmp = tempfile::tempdir().unwrap();
        copy_dir(&demo_root(), tmp.path());
        let edit = |file: &str, from: &str, to: &str| {
            let path = tmp.path().join(file);
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(from), "{file}: {from}");
            std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
        };
        edit(
            "catalog/obc_m7.toml",
            "{ value = 0.65, unit = \"W\" }",
            unreadable,
        );
        edit("requirements/R_POWER.toml", "value = 24.0", limit);
        // ほかの違反（R_STORAGE）を外して、終了コードを電力だけで決める
        std::fs::remove_file(tmp.path().join("requirements/R_STORAGE.toml")).unwrap();
        compliance(&Workspace::open(tmp.path()).unwrap()).unwrap()
    };

    for unreadable in ["{ value = 0.65, unit = \"furlong\" }", "{ unit = \"W\" }"] {
        let report = judge(unreadable, "value = 1.0");
        let power = row(&report, "R_POWER");
        assert_eq!(power.verdict, Some(Verdict::Violation), "{power:?}");
        assert!(power.detail.as_deref().unwrap().contains("OBC.power"));
        assert!(power.value.as_ref().unwrap().si > 1.0);
        assert!(power.margin.unwrap() < 0.0);
        assert!(fails(&report, false));

        let report = judge(unreadable, "value = 24.0");
        let power = row(&report, "R_POWER");
        assert_eq!(power.verdict, None, "{power:?}");
        assert_eq!(power.reason, Some(NotVerifiedReason::MissingInputs));
        assert!(power.detail.as_deref().unwrap().contains("OBC.power"));
        assert!(!fails(&report, false));
    }
}

/// 質量も同じ: 読めない質量の部品があって合計が出なくても、読めた部品だけで上限を超えていれば違反のままにする（#827）。
#[test]
fn an_unreadable_mass_does_not_hide_a_known_violation() {
    for unreadable in [
        "value       = 0.4\nunit        = \"furlong\"",
        "unit        = \"kg\"",
    ] {
        for (limit, verdict) in [
            ("value = 1.0", Some(Verdict::Violation)),
            ("value = 12.0", None),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            copy_dir(&demo_root(), tmp.path());
            let edit = |file: &str, from: &str, to: &str| {
                let path = tmp.path().join(file);
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(text.contains(from), "{file}: {from}");
                std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
            };
            edit(
                "parts/propulsion/EPT.toml",
                "value       = 0.4\nunit        = \"kg\"",
                unreadable,
            );
            edit("requirements/R_MASS.toml", "value = 12.0", limit);
            let report = compliance(&Workspace::open(tmp.path()).unwrap()).unwrap();
            let mass = row(&report, "R_MASS");
            assert_eq!(mass.verdict, verdict, "{mass:?}");
            assert!(mass.detail.as_deref().unwrap().contains("EPT.mass"));
        }
    }
}

/// 集計が使わない設定のファイルが読めなくても、読めた値だけでの違反は残る。使う設定が読めなければ、下限と言えないので未検証（#839）。
#[test]
fn only_an_unread_file_the_budget_uses_hides_a_known_violation() {
    for (file, verdict) in [
        ("analysis/comm.toml", Some(Verdict::Violation)),
        ("analysis/aocs.toml", Some(Verdict::Violation)),
        ("budget/policy.toml", None),
        ("budget/allocation.toml", None),
    ] {
        let tmp = demo_with_unreadable_mass(&[(
            "requirements/R_MASS.toml",
            "value = 12.0",
            "value = 1.0",
        )]);
        let path = tmp.path().join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("some_future_key = 0.1\n{text}")).unwrap();
        let report = compliance(&Workspace::open(tmp.path()).unwrap()).unwrap();
        let mass = row(&report, "R_MASS");
        assert_eq!(mass.verdict, verdict, "{file}: {mass:?}");
        assert!(mass.detail.as_deref().unwrap().contains("EPT.mass"));
    }
}

/// デモの `EPT.mass` の単位を読めなくし、`edits`（ファイル・元・置き換え）を当てた作業ツリー。
fn demo_with_unreadable_mass(edits: &[(&str, &str, &str)]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&demo_root(), tmp.path());
    let ept = (
        "parts/propulsion/EPT.toml",
        "value       = 0.4\nunit        = \"kg\"",
        "value       = 0.4\nunit        = \"furlong\"",
    );
    for (file, from, to) in std::iter::once(&ept).chain(edits) {
        let path = tmp.path().join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{file}: {from}");
        std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
    }
    tmp
}

/// 読めた部品だけの違反の判定にも、ハーネスの暫定見積もりを足す（足さなければ上限の内に見える）。
#[test]
fn a_known_mass_violation_counts_the_harness_allowance() {
    let judge = |allowance: &str, limit: f64| {
        let tmp = demo_with_unreadable_mass(&[
            ("budget/policy.toml", "allowance = 0.05", allowance),
            (
                "requirements/R_MASS.toml",
                "value = 12.0",
                &format!("value = {limit:?}"),
            ),
        ]);
        std::fs::remove_dir_all(tmp.path().join("harness")).unwrap();
        let report = compliance(&Workspace::open(tmp.path()).unwrap()).unwrap();
        row(&report, "R_MASS").clone()
    };
    let total = |r: &ComplianceRow| r.value.as_ref().unwrap().si;
    let bare = total(&judge("allowance = 0.0", 1.0));
    let with_harness = total(&judge("allowance = 0.05", 1.0));
    assert!(with_harness > bare * 1.01, "{with_harness} {bare}");
    // 上限（システム余裕 10 % を引いて比べる）を 2 つの合計の間に置く
    let limit = (bare + with_harness) / 2.0 * 1.1;
    let verdicts = ["allowance = 0.0", "allowance = 0.05"].map(|a| judge(a, limit).verdict);
    assert_eq!(verdicts, [None, Some(Verdict::Violation)]);

    // ハーネスは見積もりと記録の大きいほうなので、記録が読めなくても、見積もりを足した合計は下限になる
    let unread = |limit: f64| {
        let tmp = demo_with_unreadable_mass(&[(
            "requirements/R_MASS.toml",
            "value = 12.0",
            &format!("value = {limit:?}"),
        )]);
        for file in std::fs::read_dir(tmp.path().join("harness")).unwrap() {
            std::fs::write(file.unwrap().path(), "some_future_key = 0.1\n").unwrap();
        }
        let report = compliance(&Workspace::open(tmp.path()).unwrap()).unwrap();
        row(&report, "R_MASS").verdict
    };
    assert_eq!(
        [unread(limit), unread(1.0)],
        [Some(Verdict::Violation), Some(Verdict::Violation)]
    );
}

/// 読めない質量で合計が出ないときも、質量を書いていない部品の一覧と、読めない配分の行の誤りは残す。
/// 読めない部品は不足入力だけに出し、未計上の一覧には入れない。
#[test]
fn an_unreadable_mass_keeps_the_uncounted_parts_and_the_allocation_error() {
    let tmp = demo_with_unreadable_mass(&[(
        "budget/allocation.toml",
        "{ value = 1.6, unit = \"kg\" }",
        "{ value = 1.6, unit = \"V\" }",
    )]);
    let panel = tmp.path().join("parts/structure/PANEL_PZ.toml");
    let text = std::fs::read_to_string(&panel).unwrap();
    let start = text.find("[attr.mass]").unwrap();
    std::fs::write(&panel, &text[..start]).unwrap();
    let ws = Workspace::open(tmp.path()).unwrap();

    let report = compliance(&ws).unwrap();
    let mass = row(&report, "R_MASS");
    assert_eq!(mass.verdict, None, "{mass:?}");
    let detail = mass.detail.as_deref().unwrap();
    assert!(detail.contains("EPT.mass"), "{detail}");
    assert!(detail.contains("Allocation rows not read"), "{detail}");

    let view = fune_service::budget::budget(
        &ws,
        fune_service::dto::BudgetKind::Mass,
        &fune_service::dto::BudgetRequest::default(),
    )
    .unwrap();
    assert!(view.total.is_none());
    assert_eq!(view.missing.len(), 1);
    let uncounted: Vec<&str> = view.uncounted.iter().map(|u| u.part.as_str()).collect();
    assert_eq!(uncounted, ["PANEL_PZ"]);
}

/// 部品の一部の状態だけが読めないときは、同じ部品の読める状態の値も違反の判定に使う（未知の単位でも次元違いでも）。
/// 使う状態のほうが読めなければ、その部品は数えられないので未検証。
#[test]
fn an_unreadable_state_does_not_hide_the_readable_ones() {
    let judge = |off: &str, on: &str| {
        let tmp = tempfile::tempdir().unwrap();
        copy_dir(&demo_root(), tmp.path());
        let path = tmp.path().join("catalog/obc_m7.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        let mut edited = text.clone();
        for (from, value, unit) in [
            ("{ value = 0.0, unit = \"W\" }", 0.0, off),
            ("{ value = 0.65, unit = \"W\" }", 100.0, on),
        ] {
            assert!(edited.contains(from), "{from}");
            let to = format!("{{ value = {value:?}, unit = \"{unit}\" }}");
            edited = edited.replacen(from, &to, 1);
        }
        std::fs::write(&path, edited).unwrap();
        let report = compliance(&Workspace::open(tmp.path()).unwrap()).unwrap();
        row(&report, "R_POWER").clone()
    };
    for bad in ["furlong", "kg"] {
        // どのモードも OBC は on（100 W）で、上限は 24 W
        let power = judge(bad, "W");
        assert_eq!(power.verdict, Some(Verdict::Violation), "{bad}: {power:?}");
        assert!(power.value.as_ref().unwrap().si > 100.0);
        assert!(power.detail.as_deref().unwrap().contains("OBC.power"));

        let power = judge("W", bad);
        assert_eq!(power.verdict, None, "{bad}: {power:?}");
        assert_eq!(power.reason, Some(NotVerifiedReason::MissingInputs));
    }
}

/// カタログの値の形が誤っていても、部品が上書きした状態の値は違反の判定に使う。モードが使わない状態だけが読めないときも、
/// 1 つのモードが読めない状態と半分ずつ使うときも同じ。読める値だけでは上限を超えなければ未検証。
#[test]
fn a_malformed_catalog_value_does_not_hide_the_overridden_states() {
    let judge = |item: &str, from: &str, to: &str, part: &str, over: &str| {
        let tmp = tempfile::tempdir().unwrap();
        copy_dir(&demo_root(), tmp.path());
        let path = tmp.path().join(item);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{from}");
        std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
        let path = tmp.path().join(part);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("[attr.power]"));
        std::fs::write(&path, format!("{text}\n[attr.power]\n{over}\n")).unwrap();
        let report = compliance(&Workspace::open(tmp.path()).unwrap()).unwrap();
        row(&report, "R_POWER").clone()
    };
    let obc = |on: &str| {
        judge(
            "catalog/obc_m7.toml",
            "off = { value = 0.0, unit = \"W\" }",
            "off = { unit = \"W\" }",
            "parts/cdh/OBC.toml",
            &format!("on = {{ value = {on}, unit = \"W\" }}"),
        )
    };
    let cam = |on: &str| {
        judge(
            "catalog/cam_ms_5m.toml",
            "standby = { value = 1.6, unit = \"W\" }",
            "standby = { unit = \"W\" }",
            "parts/payload/CAM.toml",
            &format!("on = {{ value = {on}, unit = \"W\" }}"),
        )
    };
    for (id, power) in [("OBC.power", obc("100.0")), ("CAM.power", cam("100.0"))] {
        assert_eq!(power.verdict, Some(Verdict::Violation), "{id}: {power:?}");
        assert!(power.detail.as_deref().unwrap().contains(id), "{power:?}");
    }
    for power in [obc("0.65"), cam("6.8")] {
        assert_eq!(power.verdict, None, "{power:?}");
        assert_eq!(power.reason, Some(NotVerifiedReason::MissingInputs));
    }
}

/// 1 つのモードが読める状態と読めない状態の両方を使うときは、読める状態の寄与（時間割合を掛けた値）だけで判定する。
#[test]
fn a_mode_that_uses_an_unreadable_state_still_counts_the_readable_ones() {
    // CAM は MISSION で on（mission_rate 20 Mbit/s・電力 100 W）と standby（読めない）を半分ずつ使う
    let judge = |attr: &str, edits: &[(&str, &str)]| {
        let tmp = tempfile::tempdir().unwrap();
        copy_dir(&demo_root(), tmp.path());
        let path = tmp.path().join("catalog/cam_ms_5m.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        let (head, tail) = text.split_once(attr).unwrap();
        let mut tail = tail.to_owned();
        for (from, to) in edits {
            assert!(tail.contains(from), "{attr}: {from}");
            tail = tail.replacen(from, to, 1);
        }
        std::fs::write(&path, format!("{head}{attr}{tail}")).unwrap();
        compliance(&Workspace::open(tmp.path()).unwrap()).unwrap()
    };
    let standby = (
        "standby = { value = 1.6, unit = \"W\" }",
        "standby = { value = 1.6, unit = \"kg\" }",
    );
    let on = ("value = 6.8", "value = 100.0");

    let power = row(&judge("[attr.power]", &[standby, on]), "R_POWER").clone();
    assert_eq!(power.verdict, Some(Verdict::Violation), "{power:?}");
    let total = power.value.as_ref().unwrap().si;
    assert!(total > 50.0 && total < 100.0, "{total}");
    assert!(power.detail.as_deref().unwrap().contains("CAM.power"));

    // 読める寄与だけでは上限（24 W）を超えなければ未検証
    let power = row(&judge("[attr.power]", &[standby]), "R_POWER").clone();
    assert_eq!(power.verdict, None, "{power:?}");
    assert_eq!(power.reason, Some(NotVerifiedReason::MissingInputs));

    let standby = (
        "standby = { value = 0.0, unit = \"Mbit/s\" }",
        "standby = { value = 0.0, unit = \"kg\" }",
    );
    let storage = row(&judge("[attr.mission_rate]", &[standby]), "R_STORAGE").clone();
    assert_eq!(storage.verdict, Some(Verdict::Violation), "{storage:?}");
    assert!(
        storage
            .detail
            .as_deref()
            .unwrap()
            .contains("CAM.mission_rate")
    );
}

/// データ量も同じ: 読めたレートだけで上限を超えていれば違反のまま、超えていなければ未検証。
/// レートのほかに読めない入力（保持期間）があれば、読めたレートの保持量も下限と言えないので未検証。
#[test]
fn an_unreadable_data_rate_does_not_hide_a_known_violation() {
    let judge = |edits: &[(&str, &str, &str)]| {
        let tmp = tempfile::tempdir().unwrap();
        copy_dir(&demo_root(), tmp.path());
        for (file, from, to) in edits {
            let path = tmp.path().join(file);
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(from), "{file}: {from}");
            std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
        }
        let report = compliance(&Workspace::open(tmp.path()).unwrap()).unwrap();
        row(&report, "R_STORAGE").clone()
    };
    let bad_hk = (
        "catalog/obc_m7.toml",
        "{ value = 2.0, unit = \"kbit/s\" }",
        "{ value = 2.0, unit = \"kg\" }",
    );
    let bad_mission = (
        "catalog/cam_ms_5m.toml",
        "{ value = 20.0, unit = \"Mbit/s\" }",
        "{ value = 20.0, unit = \"kg\" }",
    );
    let bad_retention = (
        "analysis/cdh.toml",
        "{ value = 2.0, unit = \"d\" }",
        "{ value = 2.0, unit = \"kg\" }",
    );

    // 形が誤っていて読み込みが除いた値（#827）
    let malformed_hk = (bad_hk.0, bad_hk.1, "{ unit = \"kbit/s\" }");

    for unreadable in [bad_hk, malformed_hk] {
        let storage = judge(&[unreadable]);
        assert_eq!(storage.verdict, Some(Verdict::Violation), "{storage:?}");
        assert!(storage.detail.as_deref().unwrap().contains("OBC.hk_rate"));
        assert!(storage.margin.unwrap() < 0.0);
    }

    let storage = judge(&[bad_mission]);
    assert_eq!(storage.verdict, None, "{storage:?}");
    assert_eq!(storage.reason, Some(NotVerifiedReason::MissingInputs));

    // どのケースのモードも使わない状態（off）だけが読めない
    let bad_off = (
        "catalog/cam_ms_5m.toml",
        "{ value = 0.0, unit = \"Mbit/s\" }",
        "{ value = 0.0, unit = \"kg\" }",
    );
    let storage = judge(&[bad_off]);
    assert_eq!(storage.verdict, Some(Verdict::Violation), "{storage:?}");
    assert!(
        storage
            .detail
            .as_deref()
            .unwrap()
            .contains("CAM.mission_rate")
    );

    let storage = judge(&[bad_hk, bad_retention]);
    assert_eq!(storage.verdict, None, "{storage:?}");
}
