//! 自作の解析を作るコマンドと一覧（`fune tool new`・`add`・`ls`）。

use crate::tools::{Project, has_uv};
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

impl Project {
    /// `fune --json <args>` の、成功した結果。
    fn json(&self, args: &[&str]) -> Value {
        let (code, out, err) = self.fune(&[&["--json"], args].concat());
        assert_eq!(code, 0, "{out}{err}");
        serde_json::from_str(&out).unwrap()
    }

    /// `fune tool ls` の、解析 `id` の行。
    fn row(&self, id: &str) -> Value {
        let rows = self.json(&["tool", "ls"]);
        let mut rows = rows.as_array().unwrap().iter();
        rows.find(|r| r["id"] == id).cloned().unwrap()
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }
}

/// ひな形は、書き換えずに許可して動き、Python と Rust で同じ結果になる。一覧は、許可と結果の状態を示す。
#[test]
fn templates_run_as_they_are() {
    if !has_uv() {
        return;
    }
    let p = Project::demo();
    let python = p.json(&["tool", "new", "weight"]);
    assert_eq!(python["notes"].as_array().unwrap().len(), 0, "{python}");
    let files = ["tool.toml", "weight.py", "weight.py.lock"];
    assert_eq!(python["files"], serde_json::json!(files));
    assert_eq!(p.row("tools.weight")["approval"], "not_approved");

    // `test` は Cargo のパッケージの名前に使えない
    p.json(&["tool", "new", "test", "--rust"]);
    let missing = p.row("tools.test");
    let problem = missing["problem"].as_str().unwrap();
    assert!(problem.starts_with("the executable"), "{problem}");
    let cargo = std::env::var_os("CARGO").unwrap_or("cargo".into());
    let built = Command::new(cargo)
        .args([
            "build",
            "--release",
            "--offline",
            "--quiet",
            "--manifest-path",
        ])
        .arg(p.root.join("tools/test/Cargo.toml"))
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");

    let run = |id: &str| p.json(&["analyze", id, "--approve"])["output"].clone();
    let output = run("tools.weight");
    assert!(output["weight"]["value"].as_f64().unwrap() > 0.0);
    assert_eq!(output, run("tools.test"));
    let (code, out, _) = p.fune(&["check"]);
    assert_eq!(code, 0, "{out}");

    let kept = |current: bool, verdict: Value| serde_json::json!([{ "case": null, "current": current, "verdict": verdict }]);
    let row = p.row("tools.weight");
    assert_eq!(row["approval"], "approved");
    assert_eq!(row["results"], kept(true, "ok".into()));
    p.json(&["set", "CAM.mass", "1 kg"]);
    assert_eq!(p.row("tools.weight")["results"], kept(false, Value::Null));
    std::fs::write(p.root.join("tools/weight/weight.py"), "").unwrap();
    let row = p.row("tools.weight");
    assert_eq!(row["approval"], "changed");
    assert_eq!(row["changes"]["changed"], serde_json::json!(["weight.py"]));
}

/// 既にあるフォルダは、大文字と小文字だけが違う名前でも、設定ファイルが無くても、変えない。
#[test]
fn an_existing_folder_is_left_alone() {
    let p = Project::demo();
    let code = p.out.path().join("Drag.py");
    std::fs::write(&code, "print(1)\n").unwrap();
    let code = code.to_str().unwrap();
    std::fs::create_dir_all(p.root.join("tools/notes")).unwrap();
    std::fs::write(p.root.join("tools/notes/keep.txt"), "mine").unwrap();
    p.json(&["tool", "new", "drag", "--rust"]);
    let before = p.read("tools/drag/tool.toml");

    let again = [
        vec!["tool", "new", "drag"],
        vec!["tool", "add", code],
        vec!["tool", "new", "notes"],
        vec!["tool", "add", code, "--id", "notes"],
    ];
    for args in again {
        let (exit, _, err) = p.fune(&args);
        assert!(
            exit == 3 && err.contains("already exists"),
            "{args:?}: {err}"
        );
    }
    assert_eq!(p.read("tools/drag/tool.toml"), before);
    assert_eq!(p.read("tools/notes/keep.txt"), "mine");
    let notes = std::fs::read_dir(p.root.join("tools/notes")).unwrap();
    assert_eq!(notes.count(), 1);
}

/// あるコードは、書き換えずに写す。ロックファイルが隣にあれば一緒に写し、動かせないものは断る。
#[test]
fn existing_code_is_copied() {
    let p = Project::demo();
    let source = |name: &str, text: &str, mode: u32| {
        let path = p.out.path().join(name);
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path.to_str().unwrap().to_owned()
    };
    let script = source("snr.py", "print(1)\n", 0o644);
    let added = p.json(&["tool", "add", &script]);
    let note = added["notes"][0].as_str().unwrap();
    assert!(note.contains("uv lock --script snr.py"), "{note}");
    assert_eq!(p.read("tools/snr/snr.py"), "print(1)\n");

    source("snr.py.lock", "a lock", 0o644);
    let locked = p.json(&["tool", "add", &script, "--id", "locked"]);
    assert_eq!(locked["notes"], serde_json::json!([]));
    assert_eq!(p.read("tools/locked/snr.py.lock"), "a lock");

    let program = source("run it", "#!/bin/sh\n", 0o755);
    let (exit, _, err) = p.fune(&["tool", "add", &program]);
    assert!(exit == 2 && err.contains("--id"), "{err}");
    p.json(&["tool", "add", &program, "--id", "program"]);
    assert_eq!(p.row("tools.program")["program"], "run it");
    let (exit, _, err) = p.fune(&["analyze", "tools.program", "--approve"]);
    assert!(
        exit == 1 && err.contains("without writing a result"),
        "{err}"
    );

    let text = source("notes.txt", "", 0o644);
    let (exit, _, err) = p.fune(&["tool", "add", &text]);
    assert!(exit == 2 && err.contains("neither"), "{err}");
    let (exit, out, _) = p.fune(&["check"]);
    assert_eq!(exit, 0, "{out}");
}
