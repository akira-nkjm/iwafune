//! 名前の変更で、移動する部品の中の参照も書き換えられる。

use fune_store::FileSet;
use fune_store::read::design_of;
use fune_store::write::Edits;
use fune_store::write::refs::rename_part;

const PROJECT: &str = "[project]\nname = \"t\"\nschema = 2\n";

/// タンクの組立品の名前を変えると、その下のスラスタの `tank` も新しい名前になる（#696）。
#[test]
fn renaming_a_tank_assembly_rewrites_the_tank_of_its_children() {
    let mut set = FileSet::new();
    set.insert("fune.toml", PROJECT);
    set.insert("parts/T.toml", "label = \"Tank\"\n");
    set.insert(
        "parts/T/THR.toml",
        "label = \"Thruster\"\n\n[attr]\ntank = \"T\"\n",
    );
    let design = design_of(&set);
    assert!(
        design.load_diagnostics.is_empty(),
        "{:?}",
        design.load_diagnostics
    );
    let mut edits = Edits::new(&set);
    rename_part(&mut edits, &design, "T", "T2").unwrap();
    let files = edits.files();
    assert!(
        files
            .get("parts/T2/THR.toml")
            .unwrap()
            .contains("tank = \"T2\"")
    );
    assert!(files.get("parts/T/THR.toml").is_none());
}
