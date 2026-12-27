//! 書かれているのに読み込みがファイルごと飛ばしたもの（`toml.syntax`・`toml.schema`）を、書かれていないものとして扱わない
//! （設定は #839、部品・カタログ品・モードなどは #847、要求は #870）。読んだ解析は、既定値や残りの部品だけで計算を続けず、ファイルを名指しする不足入力を返す。

use fune_model::Design;
use fune_projection::{Context, MissingInput, ProjectionError, project_json};
use fune_store::FileSet;
use fune_store::read::design_of;
use std::path::Path;

/// 設定のファイルと、そのファイルが書く設定のパス。
const FILES: &[(&str, &str)] = &[
    ("analysis/aocs.toml", "analysis.aocs"),
    ("analysis/cdh.toml", "analysis.cdh"),
    ("analysis/comm.toml", "analysis.comm"),
    ("analysis/common.toml", "analysis.common"),
    ("analysis/power.toml", "analysis.power"),
    ("analysis/propulsion.toml", "analysis.propulsion"),
    ("analysis/structure.toml", "analysis.structure"),
    ("analysis/thermal.toml", "analysis.thermal"),
    ("budget/policy.toml", "budget.policy"),
    ("conditions/launch.toml", "conditions.launch"),
    ("conditions/orbit.toml", "conditions.orbit"),
    (
        "conditions/ground/TOKYO_GS.toml",
        "conditions.ground.TOKYO_GS",
    ),
];

/// デモの全ファイル（デモに無い推進系の設定を足す）。
fn demo_files() -> FileSet {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let mut files = fune_store::load(&root).expect("the demo should load").files;
    files.insert(
        "analysis/propulsion.toml",
        "dry_mass = { value = 9.0, unit = \"kg\" }\n",
    );
    files
}

/// `file` の先頭に知らないキーを足した設計。
fn with_unknown_key(files: &FileSet, file: &str) -> Design {
    let mut files = files.clone();
    let text = files.get(file).expect(file).to_owned();
    files.insert(file, format!("some_future_key = 0.1\n{text}"));
    design_of(&files)
}

fn run(design: &Design, id: &str, case: Option<&str>) -> Result<String, Vec<MissingInput>> {
    let resolved = fune_model::resolve(design);
    let ctx = match Context::new(design, &resolved, case) {
        Ok(ctx) => ctx,
        Err(m) => return Err(m.into_vec()),
    };
    match project_json(id, &ctx) {
        Ok(input) => Ok(input.to_string()),
        Err(ProjectionError::Missing(m)) => Err(m.into_vec()),
        Err(e) => panic!("{id}: {e}"),
    }
}

/// どの設定のファイルでも、ファイルの有無で入力が変わる解析は、読めないファイルを 1 件で名指しする。変わらない解析は止めない。
#[test]
fn every_analysis_that_uses_an_unread_file_names_it() {
    let files = demo_files();
    let written = design_of(&files);
    assert!(written.load_diagnostics.is_empty());
    let check = |(file, path): &(&str, &str)| {
        let mut removed = files.clone();
        removed.remove(file);
        let (removed, unread) = (design_of(&removed), with_unknown_key(&files, file));
        let mut used = 0;
        for id in fune_projection::entries().iter().map(|e| e.id) {
            for case in [None, Some("hot_imaging")] {
                let at = format!("{file}, {id}, case {case:?}");
                let ok = run(&written, id, case);
                let got = run(&unread, id, case);
                let uses = ok != run(&removed, id, case);
                used += usize::from(uses);
                match got {
                    // 任意の見積もりが読めなかったことは、入力の中に理由として残る
                    Ok(input) => assert!(!uses || input.contains(&format!("{path}: ")), "{at}"),
                    Err(missing) => {
                        let named = missing.iter().filter(|m| m.path == *path).count();
                        assert!(named == 1 || (!uses && ok.is_err()), "{at}: {missing:?}");
                        assert!(
                            !missing
                                .iter()
                                .any(|m| m.path.starts_with(&format!("{path}."))),
                            "{at}: {missing:?}"
                        );
                    }
                }
            }
        }
        // 共通の設定は、部品の遮蔽の既定値のほかは、既定ケースとして実行の入口が読む
        assert!(used > 0, "{file} is not used by any analysis");
    };
    std::thread::scope(|s| {
        for entry in FILES {
            s.spawn(|| check(entry));
        }
    });
}

/// 理由は、ファイルの名前と行と、`fune check` の診断のコードを示す。構文の誤りも同じ扱い。
#[test]
fn the_reason_names_the_file_the_line_and_the_diagnostic() {
    let files = demo_files();
    let missing = run(
        &with_unknown_key(&files, "analysis/power.toml"),
        "power.energy_balance",
        None,
    )
    .unwrap_err();
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert_eq!(missing[0].path, "analysis.power");
    assert_eq!(
        missing[0].reason,
        "analysis/power.toml, line 1: the file cannot be read, so none of its settings are used (see `toml.schema` in `fune check`)"
    );

    let mut broken = files.clone();
    broken.insert("analysis/power.toml", "orbits = 3\ninitial_soc = = 1\n");
    let missing = run(&design_of(&broken), "power.energy_balance", None).unwrap_err();
    assert!(
        missing[0]
            .reason
            .starts_with("analysis/power.toml, line 2: ")
            && missing[0].reason.contains("`toml.syntax`"),
        "{missing:?}"
    );
}

/// ケースを選ばずに既定ケースを使う解析は、既定ケースを書くファイルが読めなければ止まる。ケースを選べば止まらない。
#[test]
fn an_unread_default_case_stops_only_the_runs_that_would_use_it() {
    let design = with_unknown_key(&demo_files(), "analysis/common.toml");
    for id in ["power.orbit_generation", "power.energy_balance"] {
        let missing = run(&design, id, None).unwrap_err();
        assert!(missing.iter().any(|m| m.path == "analysis.common"), "{id}");
        assert!(run(&design, id, Some("hot_imaging")).is_ok(), "{id}");
    }
    assert!(run(&design, "power.mode_load", None).is_ok());
}

/// 部品・カタログ品・種別・モード・要求などのファイル（役割や使われ方が違うものを 1 つずつ）。
const ENTITIES: &[&str] = &[
    "parts/power/BAT.toml",
    "parts/power/SAP_PY.toml",
    "parts/comm/STX.toml",
    "parts/propulsion/EPT.toml",
    "parts/aocs/STT.toml",
    "catalog/sband_tx_2m.toml",
    "catalog/disp_6u_rs.toml",
    "modes/DOWNLINK.toml",
    "maneuvers/RAISE.toml",
    "phases/NOMINAL_OPS.toml",
    "configurations/STOWED.toml",
    "cases/hot_imaging.toml",
    "requirements/R_BAT_TEMP.toml",
    "requirements/R_DOD.toml",
    "requirements/R_FREQ_AXIAL.toml",
    "requirements/R_LINK_MARGIN.toml",
    "requirements/R_MASS.toml",
    "requirements/R_MISSION.toml",
    "requirements/R_STT_SUN.toml",
    "fune.toml",
];

/// 部品やモードのファイルでも同じ: ファイルの有無で入力が変わる解析は、読めないファイルを 1 件で名指しする。
#[test]
fn every_analysis_that_uses_an_unread_part_or_mode_names_it() {
    let files = demo_files();
    let written = design_of(&files);
    let check = |file: &str| {
        let mut removed = files.clone();
        removed.remove(file);
        let (removed, unread) = (design_of(&removed), with_unknown_key(&files, file));
        let mut stopped = 0;
        for id in fune_projection::entries().iter().map(|e| e.id) {
            for case in [None, Some("hot_imaging")] {
                let at = format!("{file}, {id}, case {case:?}");
                let ok = run(&written, id, case);
                let uses = ok != run(&removed, id, case);
                let reason = format!("{file}, line 1: ");
                match run(&unread, id, case) {
                    Ok(input) => assert!(!uses || input.contains(&reason), "{at}"),
                    Err(missing) => {
                        stopped += usize::from(ok.is_ok());
                        let named = missing.iter().filter(|m| m.reason.starts_with(&reason));
                        assert!(
                            named.count() == 1 || (!uses && ok.is_err()),
                            "{at}: {missing:?}"
                        );
                    }
                }
            }
        }
        assert!(stopped > 0, "{file} is not used by any analysis");
    };
    std::thread::scope(|s| {
        for file in ENTITIES {
            s.spawn(|| check(file));
        }
    });
}

/// 読めないファイルと関係のない解析は、これまでと同じ入力で計算する。
#[test]
fn an_analysis_unrelated_to_the_unread_file_still_runs() {
    let files = demo_files();
    let written = design_of(&files);
    for (file, id) in [
        ("parts/power/BAT.toml", "comm.link_budget"),
        ("parts/power/BAT.toml", "orbit.geometry"),
        ("parts/comm/STX.toml", "orbit.geometry"),
        ("catalog/sband_tx_2m.toml", "orbit.geometry"),
        ("modes/DOWNLINK.toml", "structure.mass_properties"),
        ("modes/DOWNLINK.toml", "comm.link_budget"),
        ("maneuvers/RAISE.toml", "power.energy_balance"),
        ("cases/cold_safe.toml", "power.energy_balance"),
        ("requirements/R_DOD.toml", "comm.link_budget"),
        ("requirements/R_POWER.toml", "power.energy_balance"),
        ("requirements/R_DEPLOY.toml", "structure.mass_properties"),
    ] {
        let got = run(&with_unknown_key(&files, file), id, None);
        assert!(got.is_ok(), "{file}, {id}: {got:?}");
        assert_eq!(got, run(&written, id, None), "{file}, {id}");
    }
}

/// 選んだケースのファイルが読めなければ、「無いケース」ではなくファイルと行を示す。
#[test]
fn the_selected_case_names_its_unread_file() {
    let design = with_unknown_key(&demo_files(), "cases/hot_imaging.toml");
    let missing = run(&design, "power.energy_balance", Some("hot_imaging")).unwrap_err();
    assert!(
        missing[0]
            .reason
            .starts_with("cases/hot_imaging.toml, line 1: "),
        "{missing:?}"
    );
}
