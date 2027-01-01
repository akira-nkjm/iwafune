//! パリティテスト（CI 必須）: 形状データの書き出し。CLI（`fune geometry export` の標準出力と `--out`）と
//! HTTP（`GET /api/v1/geometry/export`）が同じ JSON を返す。設計ファイルは変えない。

use crate::common;

use common::{cli_json, demo_copy, fune, get_json, run_cli, snapshot_files};
use serde_json::Value;

#[test]
fn geometry_export_matches_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    let before = snapshot_files(&root);
    let out = tempfile::tempdir().unwrap();
    let mut documents = Vec::new();
    for (i, (args, query)) in [
        (vec![], ""),
        (vec!["--configuration", "STOWED"], "?configuration=STOWED"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut full = vec!["geometry", "export"];
        full.extend(args);
        let printed = cli_json(&root, &full);
        let http = get_json(&rt, &root, &format!("/api/v1/geometry/export{query}"));
        assert_eq!(printed, http);

        let file = out.path().join(format!("sub{i}/geometry.json"));
        full.extend(["--out", file.to_str().unwrap()]);
        run_cli(&root, &full);
        let written: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(written, http);
        documents.push(http);
    }
    assert_eq!(snapshot_files(&root), before);

    let (base, stowed) = (&documents[0], &documents[1]);
    assert_eq!(
        (&base["format"], &base["version"]),
        (&"fune-geometry".into(), &0.into())
    );
    assert_eq!(
        (&base["configuration"], &stowed["configuration"]),
        (&Value::Null, &"STOWED".into())
    );
    let ids = |d: &Value| -> Vec<Value> {
        d["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].clone())
            .collect()
    };
    assert_eq!(ids(base), ids(stowed));
    assert_ne!(
        base["parts"], stowed["parts"],
        "STOWED places parts differently"
    );
}

#[test]
fn an_unknown_configuration_is_refused() {
    let (_t, root) = demo_copy();
    let out = fune()
        .arg("-C")
        .arg(&root)
        .args(["geometry", "export", "--configuration", "NOPE"])
        .output()
        .unwrap();
    assert!(!out.status.success());
}

/// 設計のファイルの置き場所（まだ無いファイル・`..` を通るパス・作業ディレクトリも）には書かない。設計の外の JSON は置き換えてよい。
#[test]
fn a_design_file_is_not_overwritten() {
    let (_t, root) = demo_copy();
    let before = snapshot_files(&root);
    let export = |path: &str| {
        fune()
            .current_dir(&root)
            .args(["geometry", "export", "--out", path])
            .output()
            .unwrap()
    };
    for path in [
        "fune.toml",
        "exports/../fune.toml",
        "parts/NEW.toml",
        "shapes/NEW.glb",
        "tables/NEW.csv",
        "catalog.lock",
        ".fune/history.jsonl",
    ] {
        let out = export(path);
        assert!(!out.status.success(), "{path}");
        let message = String::from_utf8_lossy(&out.stderr);
        assert!(message.contains("design file"), "{path}: {message}");
    }
    assert_eq!(snapshot_files(&root), before);
    assert!(export("exports/geometry.json").status.success());
    assert!(export("exports/geometry.json").status.success());
}

/// 設計のファイルがリンクのときは、そのリンク先にも書かない（置き換えると設計の内容を失う）。
#[cfg(unix)]
#[test]
fn the_target_of_a_linked_design_file_is_not_overwritten() {
    let (_t, root) = demo_copy();
    std::fs::create_dir_all(root.join("exports")).unwrap();
    std::fs::rename(root.join("fune.toml"), root.join("exports/input.toml")).unwrap();
    std::os::unix::fs::symlink("exports/input.toml", root.join("fune.toml")).unwrap();
    let before = std::fs::read(root.join("fune.toml")).unwrap();
    let export = |path: &str| {
        let mut fune = fune();
        fune.current_dir(&root);
        fune.args(["geometry", "export", "--out", path]);
        fune.output().unwrap()
    };
    let out = export("exports/input.toml");
    assert!(!out.status.success());
    let message = String::from_utf8_lossy(&out.stderr);
    assert!(message.contains("design file"), "{message}");
    assert_eq!(std::fs::read(root.join("fune.toml")).unwrap(), before);
    assert!(export("exports/geometry.json").status.success());
}

/// 作業ディレクトリがリンクのときも、リンク先の編集の履歴には、どちらの名前でも書かない。リンク先がルートなら、ほかの場所には書ける。
#[cfg(unix)]
#[test]
fn the_history_behind_a_linked_work_directory_is_not_overwritten() {
    use std::os::unix::fs::symlink;
    let (_t, root) = demo_copy();
    let outside = tempfile::tempdir().unwrap();
    let export = |path: &std::path::Path| {
        let mut fune = fune();
        fune.current_dir(&root);
        fune.args(["geometry", "export", "--out"]).arg(path);
        fune.output().unwrap()
    };
    let _ = std::fs::remove_dir_all(root.join(".fune"));
    symlink(outside.path(), root.join(".fune")).unwrap();
    let history = outside.path().join("history.jsonl");
    std::fs::write(&history, "history").unwrap();
    for path in [
        ".fune/history.jsonl".into(),
        ".fune/new.json".into(),
        history.clone(),
        outside.path().join("new.json"),
    ] {
        let out = export(&path);
        let message = String::from_utf8_lossy(&out.stderr);
        assert!(message.contains("design file"), "{path:?}: {message}");
    }
    assert_eq!(std::fs::read(&history).unwrap(), b"history");
    assert!(export("exports/geometry.json".as_ref()).status.success());

    // 形状ファイルのディレクトリがリンクのときも同じ
    let shapes = tempfile::tempdir().unwrap();
    let _ = std::fs::remove_dir_all(root.join("shapes"));
    symlink(shapes.path(), root.join("shapes")).unwrap();
    for path in ["shapes/a.glb".into(), shapes.path().join("a.glb")] {
        assert!(!export(&path).status.success(), "{path:?}");
    }

    std::fs::remove_file(root.join(".fune")).unwrap();
    symlink(".", root.join(".fune")).unwrap();
    assert!(export("exports/geometry.json".as_ref()).status.success());
}
