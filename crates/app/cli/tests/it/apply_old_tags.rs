//! `fune apply` は、名前を変える前のタグ（`delete_kind` など）で書いた Op のファイルを今も受け取り、
//! 新しいタグ（`remove_kind`）で書いたファイルと同じファイルを作る。

use crate::common;

use common::{assert_same_files, demo_copy, run_cli};
use serde_json::json;

#[test]
fn apply_reads_a_file_written_with_the_old_tags() {
    let (_t1, old_root) = demo_copy();
    let (_t2, new_root) = demo_copy();
    let ops = |attr: &str, remove: &str| {
        json!([
            { "op": "create_local_catalog", "name": "vendor", "path": "vendor_parts" },
            { "op": remove, "id": attr },
        ])
    };
    // 使われていない定義を足してから消す（消す Op は足したものを指す）。
    for root in [&old_root, &new_root] {
        run_cli(
            root,
            &[
                "attr",
                "add",
                "scratch_attr",
                "--label",
                "Scratch",
                "--type",
                "scalar",
                "--units",
                "g",
                "--display-unit",
                "g",
            ],
        );
    }
    let old_file = old_root.join("old_ops.json");
    let new_file = new_root.join("new_ops.json");
    // 前のタグ: add_local_catalog / delete_attribute。
    let old_json = json!([
        { "op": "add_local_catalog", "name": "vendor", "path": "vendor_parts" },
        { "op": "delete_attribute", "id": "scratch_attr" },
    ]);
    std::fs::write(&old_file, old_json.to_string()).unwrap();
    std::fs::write(
        &new_file,
        ops("scratch_attr", "remove_attribute").to_string(),
    )
    .unwrap();
    run_cli(&old_root, &["apply", old_file.to_str().unwrap()]);
    run_cli(&new_root, &["apply", new_file.to_str().unwrap()]);
    std::fs::remove_file(&old_file).unwrap();
    std::fs::remove_file(&new_file).unwrap();
    assert_same_files(&old_root, &new_root, "apply old tags vs new tags");
    run_cli(&old_root, &["fmt", "--check"]);
    run_cli(&old_root, &["check"]);
}
