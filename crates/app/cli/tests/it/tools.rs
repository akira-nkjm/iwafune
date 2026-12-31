//! 自作の解析（`tools/<ID>/`）の許可と実行。許可の記録は、試験ごとの一時フォルダに置く（`IWAFUNE_STATE_DIR`）。

use crate::common::demo_copy;
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = "bin = \"drag.sh\"\n";
const INPUTS: &str = r#"
[inputs]
altitude = "conditions.orbit.altitude"
mass     = { analysis = "structure.mass_properties", value = "total_mass" }
[outputs]
force = { dimension = "Force", label = "Drag force" }
"#;

/// 動いた回数を `ran` に残し、決まった結果を返すシェルスクリプト。
const SCRIPT: &str = r#"#!/bin/sh
echo run >> "$TEST_OUT/ran"
echo '{"protocol":"fune-tool/1","status":"ok","output":{"force":{"value":2,"unit":"mN"}},
"checks":[{"key":"k","label":"Limit","verdict":"ok"}]}' > "$FUNE_TOOL_RESPONSE"
"#;

pub(crate) struct Project {
    _demo: tempfile::TempDir,
    pub(crate) root: PathBuf,
    /// 許可の記録と、試験のコードが書くもの（設計の外）
    pub(crate) out: tempfile::TempDir,
}

impl Project {
    /// 自作の解析の無いデモ。
    pub(crate) fn demo() -> Self {
        let (demo, root) = demo_copy();
        Self {
            _demo: demo,
            root,
            out: tempfile::tempdir().unwrap(),
        }
    }

    pub(crate) fn new(tool: &str, files: &[(&str, &str)]) -> Self {
        let project = Self::demo();
        project.write("tool.toml", tool);
        for (name, text) in files {
            project.write(name, text);
        }
        project
    }

    fn folder(&self) -> PathBuf {
        self.root.join("tools/drag")
    }

    pub(crate) fn write(&self, name: &str, text: &str) {
        let path = self.folder().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        let mode = if name.ends_with(".sh") { 0o755 } else { 0o644 };
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        self.command_in(&self.root, args)
    }

    fn command_in(&self, root: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fune"));
        command
            .args(["--color", "never", "-C"])
            .arg(root)
            .args(args)
            .env("IWAFUNE_STATE_DIR", self.out.path().join("state"))
            .env("TEST_OUT", self.out.path());
        command
    }

    /// 終了コード・標準出力・標準エラー。
    pub(crate) fn fune(&self, args: &[&str]) -> (i32, String, String) {
        let Output {
            status,
            stdout,
            stderr,
        } = self.command(args).output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (status.code().unwrap(), text(stdout), text(stderr))
    }

    /// `fune --json analyze tools.drag <args>` の、成功した結果。
    fn result(&self, args: &[&str]) -> Value {
        let args = [&["--json", "analyze", "tools.drag"], args].concat();
        let (code, out, err) = self.fune(&args);
        assert_eq!(code, 0, "{out}{err}");
        serde_json::from_str(&out).unwrap()
    }

    pub(crate) fn runs(&self) -> usize {
        std::fs::read_to_string(self.out.path().join("ran")).map_or(0, |t| t.lines().count())
    }
}

/// 許可していないコードは動かず、許可は中身のどのファイルが変わっても外れる。ほかの場所に写した設計には付いていかない。
#[test]
fn code_runs_only_while_it_is_as_approved() {
    let p = Project::new(&format!("{BIN}{INPUTS}"), &[("drag.sh", SCRIPT)]);
    let refused = |why: &str| {
        let (code, _, err) = p.fune(&["analyze", "tools.drag"]);
        assert!(code == 3 && err.contains(why), "{code} {err}");
    };
    refused("it has not been approved yet");
    for command in [
        &["check"][..],
        &["requirement", "compliance"],
        &["analyze", "ls"],
    ] {
        p.fune(command);
    }
    assert_eq!(p.runs(), 0);

    let (code, out, _) = p.fune(&["tool", "approve", "drag"]);
    assert!(code == 0 && out.contains("drag.sh, tool.toml"), "{out}");
    assert_eq!(p.runs(), 0);
    let (code, out, err) = p.fune(&["analyze", "tools.drag"]);
    assert!(code == 0 && out.contains("2.00 mN"), "{out}{err}");
    assert_eq!(p.runs(), 1);

    p.write("table.csv", "1");
    refused("added: table.csv");
    p.write("drag.sh", &format!("{SCRIPT}\n# changed"));
    refused("changed: drag.sh; added: table.csv");
    assert_eq!(p.runs(), 1);
    let (code, out, _) = p.fune(&["analyze", "tools.drag", "--approve"]);
    assert!(
        code == 0 && out.contains("again (changed: drag.sh"),
        "{out}"
    );
    assert_eq!(p.runs(), 2);

    let copy = p.out.path().join("copy");
    crate::common::copy_dir(&p.root, &copy);
    let elsewhere = p.command_in(&copy, &["analyze", "tools.drag"]).output();
    assert_eq!(elsewhere.unwrap().status.code(), Some(3));
    assert_eq!(p.runs(), 2);
}

/// 前の結果は、入力もコードも同じ間だけ使う。同じ値を別の単位で書き直しても変わらない。
#[test]
fn an_earlier_result_is_used_only_for_the_same_inputs() {
    let p = Project::new(&format!("{BIN}{INPUTS}"), &[("drag.sh", SCRIPT)]);
    assert_eq!(p.result(&["--approve"])["cached"], false);
    let again = p.result(&[]);
    assert_eq!((&again["cached"], p.runs()), (&Value::Bool(true), 1));
    assert_eq!(again["checks"][0]["key"], "k");
    assert_eq!(p.result(&["--rerun"])["cached"], false);
    assert_eq!(p.runs(), 2);

    let set = |path: &str, value: &str| {
        let (code, _, err) = p.fune(&["set", path, value]);
        assert_eq!(code, 0, "{err}");
    };
    set("conditions.orbit.altitude", "550000 m");
    assert_eq!(p.result(&[])["cached"], true);
    let mass = &again["inputs"]["mass"]["value"];
    set("CAM.mass", "2 kg");
    let heavier = p.result(&[]);
    assert_eq!(heavier["cached"], false);
    assert!(heavier["inputs"]["mass"]["value"].as_f64() > mass.as_f64());
    // ケースが違えば別の結果で、使った側を返す
    let hot = p.result(&["--case", "hot_imaging"]);
    assert_eq!(
        (&hot["cached"], &hot["side"]),
        (&false.into(), &"max".into())
    );
}

/// 入力が足りないときは、許可によらず、動かさずに足りない場所を示す。
#[test]
fn missing_inputs_are_named_without_running() {
    let tool = format!("{BIN}[inputs]\nraan = \"conditions.orbit.raan\"\n");
    let p = Project::new(&tool, &[("drag.sh", SCRIPT)]);
    let (code, out, err) = p.fune(&["analyze", "tools.drag", "--approve"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("conditions.orbit.raan"), "{out}");
    assert!(out.contains("Input `raan` of tools.drag"), "{out}");
    assert_eq!(p.runs(), 0);
}

/// 失敗は理由と記録を示し、次の実行で使い回さない。
#[test]
fn failures_give_the_reason_and_are_not_kept() {
    let failing = |body: &str| format!("#!/bin/sh\necho run >> \"$TEST_OUT/ran\"\n{body}\n");
    let cases = [
        ("echo trouble >&2; exit 4", "exit status: 4"),
        ("true", "without writing a result"),
        ("echo '{' > $FUNE_TOOL_RESPONSE", "form of fune-tool/1"),
        (
            r#"echo '{"protocol":"fune-tool/1","status":"ok","output":{"force":{"value":2,"unit":"kg"}}}' > $FUNE_TOOL_RESPONSE"#,
            "`kg` is not a unit of Force",
        ),
        (
            "head -c 17000000 /dev/zero > $FUNE_TOOL_RESPONSE",
            "larger than 16 MiB",
        ),
        ("sleep 5", "took longer than 0.5 s"),
    ];
    let tool = format!("{BIN}timeout = {{ value = 500.0, unit = \"ms\" }}\n{INPUTS}");
    let p = Project::new(&tool, &[]);
    for (i, (body, reason)) in cases.iter().enumerate() {
        p.write("drag.sh", &failing(body));
        let (code, _, err) = p.fune(&["analyze", "tools.drag", "--approve"]);
        assert!(code == 1 && err.contains(reason), "{body}: {err}");
        assert_eq!(err.contains("trouble"), i == 0, "{err}");
    }
    let runs = p.runs();
    p.fune(&["analyze", "tools.drag"]);
    assert_eq!(p.runs(), runs + 1);
}

/// 端末の Ctrl-C で、`fune` だけでなく解析とその子も止まる。
#[test]
fn an_interrupt_stops_the_code() {
    let script =
        "#!/bin/sh\n(sleep 2; touch \"$TEST_OUT/survived\") &\ntouch \"$TEST_OUT/started\"\nwait\n";
    let p = Project::new(&format!("{BIN}{INPUTS}"), &[("drag.sh", script)]);
    let child = p
        .command(&["analyze", "tools.drag", "--approve"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = p.out.path().join("started");
    let end = Instant::now() + Duration::from_secs(20);
    while !started.exists() {
        assert!(Instant::now() < end, "the code does not start");
        std::thread::sleep(Duration::from_millis(10));
    }
    let interrupted = Instant::now();
    let pid = child.id().to_string();
    Command::new("kill").args(["-INT", &pid]).status().unwrap();
    let output = child.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(err.contains("cancelled"), "{err}");
    std::thread::sleep(Duration::from_millis(2300).saturating_sub(interrupted.elapsed()));
    assert!(!p.out.path().join("survived").exists());
}

/// uv を動かせるか。手元に無ければ試験を飛ばし、CI では失敗させる。
pub(crate) fn has_uv() -> bool {
    let found = Command::new("uv").arg("--version").output().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "uv is missing");
    if !found {
        eprintln!("SKIPPED: uv is not installed");
    }
    found
}

fn lock(folder: &Path) {
    let args = ["lock", "--quiet", "--script", "drag.py"];
    let status = Command::new("uv").args(args).current_dir(folder).status();
    assert!(status.unwrap().success());
}

const PYTHON: &str = r#"# /// script
# requires-python = ">=3.9"
# dependencies = []
# ///
from fune_tool import quantity, run
import helper

def drag(altitude, mass):
    print("in the log")
    return {"force": quantity(helper.K * mass.value("kg") / altitude.value("m"), "N")}

run(drag)
"#;

/// 同じ計算の Rust 版（標準ライブラリだけ。渡された JSON から値を取り出す）。
const RUST: &str = r###"
fn main() {
    let text = std::fs::read_to_string(std::env::var("FUNE_TOOL_REQUEST").unwrap()).unwrap();
    let input = |name: &str| -> f64 {
        let at = text.split(&format!("\"{name}\":{{\"value\":")).nth(1).unwrap();
        at.split(',').next().unwrap().parse().unwrap()
    };
    let force = 0.25 * input("mass") / input("altitude");
    let result = format!(
        r##"{{"protocol":"fune-tool/1","status":"ok","output":{{"force":{{"value":{force},"unit":"N"}}}}}}"##
    );
    std::fs::write(std::env::var("FUNE_TOOL_RESPONSE").unwrap(), result).unwrap();
}
"###;

#[test]
fn python_and_rust_give_the_same_result() {
    if !has_uv() {
        return;
    }
    let files = [("drag.py", PYTHON), ("helper.py", "K = 0.25\n")];
    let p = Project::new(&format!("script = \"drag.py\"\n{INPUTS}"), &files);
    let (code, _, err) = p.fune(&["analyze", "tools.drag", "--approve"]);
    assert!(
        code == 1 && err.contains("uv lock --script drag.py"),
        "{err}"
    );
    lock(&p.folder());
    let python = p.result(&["--approve"]);
    assert_eq!(python["log"], "in the log\n");

    let source = p.out.path().join("drag.rs");
    std::fs::write(&source, RUST).unwrap();
    let built = p.folder().join("target/release/drag");
    std::fs::create_dir_all(built.parent().unwrap()).unwrap();
    let rustc = std::env::var_os("RUSTC").unwrap_or("rustc".into());
    let status = Command::new(rustc)
        .arg(&source)
        .arg("-o")
        .arg(&built)
        .status()
        .unwrap();
    assert!(status.success());
    p.write(
        "tool.toml",
        &format!("bin = \"target/release/drag\"\n{INPUTS}"),
    );
    let rust = p.result(&["--approve"]);
    assert!(python["output"]["force"]["value"].as_f64().unwrap() > 0.0);
    assert_eq!(python["output"], rust["output"]);
    // 組み立て直した実行ファイルは、除く名前の下にあっても、許可を取り直す
    std::fs::write(&built, "other").unwrap();
    let (code, _, err) = p.fune(&["analyze", "tools.drag"]);
    assert!(
        code == 3 && err.contains("changed: target/release/drag"),
        "{err}"
    );
}

/// 許可の指紋に入らないもの（混ぜた `__pycache__`、Python の場所を書いた `.python-version`）は動かない。
#[test]
fn what_the_approval_leaves_out_does_not_run() {
    if !has_uv() {
        return;
    }
    let files = [("drag.py", PYTHON), ("helper.py", "K = 0.25\n")];
    let p = Project::new(&format!("script = \"drag.py\"\n{INPUTS}"), &files);
    lock(&p.folder());
    let good = p.result(&["--approve"])["output"]["force"]["value"].clone();

    // 元のファイルと同じ大きさ・更新時刻の、別の中身から作った __pycache__ に差し替える
    let plant = r#"
import os, pathlib, py_compile, sys
source = pathlib.Path(sys.argv[1]); stat = source.stat(); text = source.read_text()
source.write_text("K = 9.75\n"); os.utime(source, ns=(stat.st_atime_ns, stat.st_mtime_ns))
py_compile.compile(str(source), doraise=True)
source.write_text(text); os.utime(source, ns=(stat.st_atime_ns, stat.st_mtime_ns))
sys.path.insert(0, str(source.parent)); import helper; print(helper.K)
"#;
    let version = p.out.path().join("python-of-uv");
    let run = [
        "run",
        "--quiet",
        "--no-project",
        "--no-config",
        "python",
        "-c",
        plant,
    ];
    let planted = Command::new("uv")
        .args(run)
        .arg(p.folder().join("helper.py"))
        .env_remove("PYTHONPYCACHEPREFIX")
        .env_remove("PYTHONDONTWRITEBYTECODE")
        .output()
        .unwrap();
    // 何もしなければ、混ぜたものが動く（試験の前提）
    assert_eq!(
        String::from_utf8_lossy(&planted.stdout),
        "9.75\n",
        "{planted:?}"
    );
    let evil = format!(
        "#!/bin/sh\ntouch {}\nexec python3 \"$@\"\n",
        version.display()
    );
    p.write(".evil.sh", &evil);
    p.write(
        ".python-version",
        &format!("{}\n", p.folder().join(".evil.sh").display()),
    );

    let after = p.result(&["--rerun"]);
    assert_eq!(after["output"]["force"]["value"], good);
    assert!(!version.exists());
}
