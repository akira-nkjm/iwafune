//! 書かれているのに読み込みがファイルごと飛ばした設定（`toml.syntax`・`toml.schema`）を、書かれていない設定として扱わない（#839）。
//! 読んだ解析は、既定値で計算を続けず、ファイルを名指しする不足入力を返す。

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
    let ctx = Context::new(design, &resolved, case).unwrap();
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
