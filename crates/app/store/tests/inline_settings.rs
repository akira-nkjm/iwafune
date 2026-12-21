//! インライン表で書かれた設定の中を書き換える（#729）。

use fune_model::value::SettingValue;
use fune_store::FileSet;
use fune_store::write::Edits;
use fune_store::write::entities::set_setting;

const FILE: &str = "analysis/thermal.toml";

fn keys(path: &[&str]) -> Vec<String> {
    path.iter().map(|k| (*k).to_owned()).collect()
}

/// インライン表の親を解除したあとで、同じ親の下へ値を書き直せる（熱の面の表で「解除 → 再追加」の順に適用される）。
#[test]
fn an_unset_parent_of_an_inline_table_can_be_set_again() {
    let mut set = FileSet::new();
    set.insert(
        FILE,
        "surface = { P = { grey = 1.0 }, Q = { grey = 1.0 } }\n",
    );
    let mut edits = Edits::new(&set);
    set_setting(&mut edits, FILE, &keys(&["surface", "P"]), None).unwrap();
    set_setting(
        &mut edits,
        FILE,
        &keys(&["surface", "P", "grey"]),
        Some(&SettingValue::Number(0.5)),
    )
    .unwrap();
    let text = edits.files().get(FILE).unwrap();
    assert!(text.contains("P = { grey = 0.5 }"), "{text}");
    assert!(text.contains("Q = { grey = 1.0 }"), "{text}");
}

/// 解除する対象がインライン表の中に無くても、エラーにしない（既に無い）。
#[test]
fn unsetting_a_missing_key_in_an_inline_table_is_a_no_op() {
    let mut set = FileSet::new();
    set.insert(FILE, "surface = { Q = { grey = 1.0 } }\n");
    let mut edits = Edits::new(&set);
    set_setting(&mut edits, FILE, &keys(&["surface", "P", "grey"]), None).unwrap();
    let text = edits.files().get(FILE).unwrap();
    assert!(text.contains("Q = { grey = 1.0 }"), "{text}");
}
