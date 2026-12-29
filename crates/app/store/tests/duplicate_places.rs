//! 同じ名前が別の場所にあるときの読み込み（編集先の登録と、同名のグループ）。

use fune_model::Design;
use fune_model::design::{EntityKey, NodeRef};
use fune_store::FileSet;
use fune_store::read::design_of;

const PROJECT: &str =
    "[project]\nname = \"t\"\nschema = 2\n\n[[catalog]]\nname = \"local\"\npath = \"catalog\"\n";
const DS: &str = "kind = \"datasheet\"\nref = \"https://example.com/rw.pdf\"\n";

fn design(files: &[(&str, &str)]) -> Design {
    let mut set = FileSet::new();
    set.insert("fune.toml", PROJECT);
    for (path, text) in files {
        set.insert(*path, *text);
    }
    design_of(&set)
}

/// 読めなかった最初のファイルでなく、実際に読めたファイルが編集先になる（#696）。
#[test]
fn a_file_that_failed_to_load_is_not_the_edit_target() {
    let d = design(&[
        ("sources/a/ds.toml", "kind = = broken\n"),
        ("sources/b/ds.toml", DS),
    ]);
    assert!(d.sources.contains_key("ds"));
    assert_eq!(
        d.source_map.file_of(&EntityKey::Source("ds".into())),
        Some("sources/b/ds.toml")
    );
    let items = design(&[
        ("catalog/a/x.toml", "kind = = broken\n"),
        ("catalog/b/x.toml", "kind = \"reaction_wheel\"\n"),
    ]);
    assert_eq!(
        items
            .source_map
            .file_of(&EntityKey::Catalog("local/x".into())),
        Some("catalog/b/x.toml")
    );
}

/// 読めたファイルが無ければ、これまでどおり最初のファイルを位置にする。
#[test]
fn the_first_file_is_kept_when_none_loads() {
    let d = design(&[
        ("sources/a/ds.toml", "kind = = broken\n"),
        ("sources/b/ds.toml", "kind = = broken\n"),
    ]);
    assert_eq!(
        d.source_map.file_of(&EntityKey::Source("ds".into())),
        Some("sources/a/ds.toml")
    );
}

/// 別のディレクトリの同名のグループは、黙って 1 つにしない（#696）。
#[test]
fn groups_with_the_same_name_in_different_places_are_reported() {
    let d = design(&[
        ("parts/power/spares/A.toml", "label = \"A\"\n"),
        ("parts/payload/spares/B.toml", "label = \"B\"\n"),
    ]);
    let dup: Vec<_> = d
        .load_diagnostics
        .iter()
        .filter(|x| x.code == "id.duplicate")
        .collect();
    assert_eq!(dup.len(), 1, "{:?}", d.load_diagnostics);
    assert!(dup[0].message.contains("spares"), "{}", dup[0].message);
    assert!(
        dup[0].message.contains("parts/power/spares"),
        "{}",
        dup[0].message
    );
    assert!(
        dup[0].message.contains("parts/payload/spares"),
        "{}",
        dup[0].message
    );
    // 同じ場所の 2 つの部品は、同じグループを共有してよい
    let same = design(&[
        ("parts/power/spares/A.toml", "label = \"A\"\n"),
        ("parts/power/spares/B.toml", "label = \"B\"\n"),
    ]);
    assert!(
        same.load_diagnostics.is_empty(),
        "{:?}",
        same.load_diagnostics
    );
    assert!(matches!(
        same.parts["A"].parent,
        Some(NodeRef::Group(ref g)) if g.as_str() == "spares"
    ));
}

/// 同じ ID の部品のファイルがどれも読めず、種別が揃わなければ（片方が構文の誤りで拾えない場合も）、どの種別でもありうるとみなす。
/// どれかを読めていれば、その部品は読めなかったことにしない。
#[test]
fn a_part_unread_at_every_place_has_a_known_kind_only_when_the_files_agree() {
    use fune_model::role::Role;
    let battery = "some_future_key = 1\nkind = \"battery\"\n";
    let may_be_a_transceiver = |a: &str, b: &str| {
        let d = design(&[("parts/a/X.toml", a), ("parts/b/X.toml", b)]);
        !d.unread_parts(Some(&[Role::Transceiver])).is_empty()
    };
    assert!(!may_be_a_transceiver(battery, battery));
    for other in [
        "kind = = broken\n",
        "some_future_key = 1\nkind = \"transceiver\"\n",
    ] {
        assert!(may_be_a_transceiver(battery, other), "{other}");
        assert!(may_be_a_transceiver(other, battery), "{other}");
        assert!(!may_be_a_transceiver("kind = \"battery\"\n", other));
    }
}
