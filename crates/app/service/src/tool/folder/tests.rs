use super::*;
use std::os::unix::fs::symlink;

fn project(files: &[&str]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for name in files {
        write(&root, name, name);
    }
    root
}

fn write(root: &tempfile::TempDir, name: &str, text: &str) {
    let path = root.path().join("tools/a").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn python() -> Tool {
    toml_tool(Some("a.py"), None)
}

fn toml_tool(script: Option<&str>, bin: Option<&str>) -> Tool {
    let json = serde_json::json!({ "id": "a", "script": script, "bin": bin });
    serde_json::from_value(json).unwrap()
}

fn names(root: &tempfile::TempDir, tool: &Tool) -> Result<Vec<String>> {
    Folder::read(root.path(), tool).map(|f| f.contents.0.into_keys().collect())
}

/// 除くのは、動かすときにも読ませない名前だけ。Python から `import` できる `target` は、Python の解析では除かない。
#[test]
fn only_names_that_the_run_does_not_use_are_left_out() {
    let files = [
        "a.py",
        "a.py.lock",
        "tool.toml",
        "data/t.csv",
        ".venv/x",
        ".python-version",
        "data/__pycache__/a.pyc",
        "target/b.py",
        "target/release/a",
    ];
    let root = project(&files);
    assert_eq!(
        names(&root, &python()).unwrap(),
        [
            "a.py",
            "a.py.lock",
            "data/t.csv",
            "target/b.py",
            "target/release/a",
            "tool.toml"
        ]
    );
    let binary = toml_tool(None, Some("target/release/a"));
    assert_eq!(
        names(&root, &binary).unwrap(),
        [
            "a.py",
            "a.py.lock",
            "data/t.csv",
            "target/release/a",
            "tool.toml"
        ]
    );
}

/// 名前か中身が変われば指紋が変わる。名前と中身の境目をずらしても同じにはならない。
#[test]
fn the_fingerprint_follows_names_and_contents() {
    let root = project(&["a.py", "a.py.lock"]);
    let print = || {
        let folder = Folder::read(root.path(), &python()).unwrap();
        folder.contents.fingerprint()
    };
    let first = print();
    assert_eq!(first, print());
    write(&root, "a.py.lock", "changed");
    let second = print();
    assert_ne!(first, second);
    write(&root, "a.py.lock", "a.py.lock");
    assert_eq!(first, print());
    write(&root, "b", "");
    assert_ne!(first, print());
}

#[test]
fn links_out_of_the_folder_and_missing_files_are_refused() {
    let error = |root: &tempfile::TempDir, tool: &Tool| names(root, tool).unwrap_err().to_string();
    let root = project(&["a.py"]);
    assert!(error(&root, &python()).contains("uv lock --script a.py"));
    write(&root, "a.py.lock", "");
    let folder = root.path().join("tools/a");
    symlink("a.py", folder.join("inside")).unwrap();
    assert!(
        names(&root, &python())
            .unwrap()
            .contains(&"inside".to_owned())
    );
    write(&root, "../secret", "");
    symlink("../secret", folder.join("out")).unwrap();
    let message = error(&root, &python());
    assert!(message.contains("outside the folder"), "{message}");
    std::fs::remove_file(folder.join("out")).unwrap();
    let message = error(&root, &toml_tool(None, Some("bin/a")));
    assert!(message.contains("build it first"), "{message}");
    // フォルダそのものがリンクのとき
    symlink(&folder, root.path().join("tools/b")).unwrap();
    let mut linked = python();
    linked.id = "b".into();
    assert!(error(&root, &linked).contains("its folder is a link"));
}
