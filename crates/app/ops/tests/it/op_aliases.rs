//! Op の名前の統一（Create / Remove / Replace）の前の JSON の互換性。
//! 古いタグ（`add_catalog_source` など）の JSON が今も読め、書き出すのは新しいタグだけであること。

use fune_model::Id;
use fune_model::builtin;
use fune_model::design::{Net, NetKind};
use fune_ops::Op;
use serde_json::{Value, json};

/// 名前を変えた Op の見本（新しい名前の変種）と、前のタグ。
fn renamed() -> Vec<(Op, &'static str, &'static str)> {
    let mut attr = builtin::attributes()["max_torque"].clone();
    attr.id = Id::new("max_torque_2");
    let mut kind = builtin::kinds()["heater"].clone();
    kind.id = Id::new("film_heater");
    vec![
        (
            Op::CreateCatalogSource {
                name: "lab".into(),
                git: "https://example.com/catalog.git".into(),
                rev: Some("main".into()),
            },
            "create_catalog_source",
            "add_catalog_source",
        ),
        (
            Op::CreateLocalCatalog {
                name: "vendor".into(),
                path: "vendor_parts".into(),
            },
            "create_local_catalog",
            "add_local_catalog",
        ),
        (
            Op::ReplaceAttribute { def: attr },
            "replace_attribute",
            "update_attribute",
        ),
        (Op::ReplaceKind { def: kind }, "replace_kind", "update_kind"),
        (
            Op::RemoveAttribute {
                id: "max_torque_2".into(),
            },
            "remove_attribute",
            "delete_attribute",
        ),
        (
            Op::RemoveKind {
                id: "film_heater".into(),
            },
            "remove_kind",
            "delete_kind",
        ),
        (
            Op::ReplaceNet {
                net: Net::new("P5V_PL", NetKind::Power),
            },
            "replace_net",
            "update_net",
        ),
    ]
}

#[test]
fn new_tags_are_written_and_round_trip() {
    for (op, new, old) in renamed() {
        let json = serde_json::to_value(&op).unwrap();
        assert_eq!(json["op"], new, "{old}");
        let back: Op = serde_json::from_value(json).unwrap();
        assert_eq!(back, op, "{new}");
    }
}

#[test]
fn every_old_tag_still_reads_as_the_new_variant() {
    for (op, new, old) in renamed() {
        let mut json = serde_json::to_value(&op).unwrap();
        json["op"] = Value::String(old.to_owned());
        let back: Op = serde_json::from_value(json.clone())
            .unwrap_or_else(|e| panic!("{old} no longer reads: {e}"));
        assert_eq!(back, op, "{old} -> {new}");
        // 読んだあとに書き出すのは新しいタグ。
        assert_eq!(serde_json::to_value(&back).unwrap()["op"], new);
    }
}

#[test]
fn old_tag_json_written_by_hand_reads() {
    let cases = [
        (
            json!({ "op": "add_catalog_source", "name": "a", "git": "g" }),
            Op::CreateCatalogSource {
                name: "a".into(),
                git: "g".into(),
                rev: None,
            },
        ),
        (
            json!({ "op": "add_local_catalog", "name": "v", "path": "p" }),
            Op::CreateLocalCatalog {
                name: "v".into(),
                path: "p".into(),
            },
        ),
        (
            json!({ "op": "delete_attribute", "id": "x" }),
            Op::RemoveAttribute { id: "x".into() },
        ),
        (
            json!({ "op": "delete_kind", "id": "y" }),
            Op::RemoveKind { id: "y".into() },
        ),
    ];
    for (json, want) in cases {
        let got: Op = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(got, want, "{json}");
    }
}
