//! 読めなかった要求のファイルから拾う確かめる先（#870）。知らないキーがどこにあっても、書かれている欄は分かったものとして残す。

use fune_model::Design;
use fune_model::design::{BudgetKind, RequirementInput};
use fune_store::FileSet;
use fune_store::read::design_of;

/// `[verify]` の中身が `verify` で、知らないキーがある要求 `R` だけの設計。
fn with_verify(verify: &str) -> Design {
    let mut files = FileSet::new();
    files.insert("fune.toml", "[project]\nname = \"t\"\nschema = 2\n");
    files.insert(
        "requirements/R.toml",
        format!(
            "statement = \"s\"\nquantity = \"Dimensionless\"\n\
             [constraint]\nkind = \"at_least\"\nvalue = {{ value = 3.0 }}\n[verify]\n{verify}\n"
        ),
    );
    let design = design_of(&files);
    assert!(design.requirements.is_empty(), "{verify}");
    assert_eq!(design.unread_requirements.len(), 1, "{verify}");
    design
}

/// 基準になるかもしれない判定: 回線余裕、電力束密度、放電深度、質量の上限、電力の上限。
fn may_set(d: &Design) -> [bool; 5] {
    let criterion = |analysis, key| !d.unread_criteria(analysis, key).is_empty();
    let limit = |kind| !d.unread_budget_limits(kind).is_empty();
    [
        criterion("comm.link_budget", "margin:s@GS"),
        criterion("comm.link_budget", "pfd:s@GS"),
        criterion("power.energy_balance", "dod"),
        limit(BudgetKind::Mass),
        limit(BudgetKind::Power),
    ]
}

#[test]
fn an_unknown_key_in_verify_keeps_the_written_target() {
    let link = "analysis = \"comm.link_budget\"";
    for (verify, expected) in [
        (
            format!("{link}\ncheck = \"margin\"\nfuture = 1"),
            [true, false, false, false, false],
        ),
        (
            "budget = \"mass\"\nfuture = 1".to_owned(),
            [false, false, false, true, false],
        ),
        // 欄の名前の誤りかもしれないので、書かれていない欄は分からない
        (
            format!("{link}\nchekc = \"margin\""),
            [true, true, false, false, false],
        ),
        ("budgte = \"mass\"".to_owned(), [true; 5]),
        // 値が読めない欄だけが分からない
        (
            format!("{link}\ncheck = 3"),
            [true, true, false, false, false],
        ),
        (
            "budget = \"mas\"".to_owned(),
            [false, false, false, true, true],
        ),
    ] {
        let d = with_verify(&verify);
        assert_eq!(may_set(&d), expected, "{verify}");
        assert!(
            d.unread_inputs(RequirementInput::MissionDuration)
                .is_empty()
        );
    }
}
