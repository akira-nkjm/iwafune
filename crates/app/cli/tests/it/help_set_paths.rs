//! `fune set --help` は、`fune set` が読むパスの形（部品・設定・レコードの欄）を全部挙げる。
//! レコードの集まりの名前は fune-model の `RecordKind` から取る（足したのに help が古いままにならないように）。

use crate::common::fune;
use fune_service::dto::RecordKind;

#[test]
fn set_help_lists_every_path_form_it_reads() {
    let out = fune().args(["set", "--help"]).output().unwrap();
    assert!(out.status.success());
    let help = String::from_utf8(out.stdout).unwrap();
    let flat = help.split_whitespace().collect::<Vec<_>>().join(" ");
    for collection in RecordKind::NAMES {
        assert!(
            flat.contains(&format!("`{collection}")) || flat.contains(&format!("{collection}.")),
            "`fune set --help` does not mention the `{collection}` path"
        );
    }
    for form in ["conditions.", "analysis.", "budget.", "phases."] {
        assert!(flat.contains(form), "{form}");
    }
}
