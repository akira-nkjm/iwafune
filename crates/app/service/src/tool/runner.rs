//! 許可の済んだコードの起動。Python は uv で環境をそろえてから（ここまでは時間制限に入れない）、ネットワークなしで動かす。
//! 実行ファイルはそのまま動かす。どちらも、フォルダを作業ディレクトリにし、受け渡しのファイルは一時フォルダに置く。

use super::folder::{Folder, Program};
use super::process::{self, End};
use super::response::reported_failure;
use super::{PYTHON_LIBRARY, PYTHON_LIBRARY_FILE, REQUEST_VARIABLE, RESPONSE_VARIABLE};
use std::io::{self, Read};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// uv が環境をそろえる（パッケージや Python を取ってくる）時間の上限。
const PREPARE_LIMIT: Duration = Duration::from_secs(600);

/// 結果の JSON の大きさの上限。
const RESPONSE_LIMIT: u64 = 16 * 1024 * 1024;

const UV_MISSING: &str = "uv is not installed, or not on PATH. fune runs analyses in Python with uv; to install it, see https://docs.astral.sh/uv/getting-started/installation/";

/// コードが書いた結果と、その記録。
#[derive(Debug)]
pub(super) struct Written {
    pub(super) response: String,
    pub(super) log: String,
}

/// 結果が得られなかった理由と、それまでの記録。
#[derive(Debug, Default)]
pub(super) struct Failure {
    pub(super) error: String,
    pub(super) log: String,
}

impl Failure {
    fn new(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            log: String::new(),
        }
    }
}

/// コードを動かして、書かれた結果を読む。**許可を確かめてから呼ぶ。**
pub(super) fn run(
    folder: &Folder,
    request: &str,
    limit: Duration,
    cancel: &AtomicBool,
) -> Result<Written, Failure> {
    let no_place = |e: io::Error| Failure::new(format!("Cannot use a temporary folder: {e}"));
    let place = tempfile::tempdir().map_err(no_place)?;
    let at = |name: &str| place.path().join(name);
    std::fs::write(at("request.json"), request).map_err(no_place)?;
    let mut command = match &folder.program {
        Program::Python(script) => {
            let library = at("lib");
            std::fs::create_dir(&library)
                .and_then(|()| std::fs::write(library.join(PYTHON_LIBRARY_FILE), PYTHON_LIBRARY))
                .map_err(no_place)?;
            prepare(uv("sync", &[], script, place.path()), folder, cancel)?;
            let mut run = uv("run", &["--offline", "--quiet"], script, place.path());
            run.env("PYTHONPATH", library);
            run
        }
        Program::Binary(bin) => Command::new(folder.dir.join(bin)),
    };
    command
        .current_dir(&folder.dir)
        .env(REQUEST_VARIABLE, at("request.json"))
        .env(RESPONSE_VARIABLE, at("response.json"));
    let finished = process::run(command, limit, cancel).map_err(|e| cannot_start(folder, &e))?;
    let response = read_response(&at("response.json"));
    let failed = |error: String| Failure {
        error,
        log: finished.log.clone(),
    };
    match finished.end {
        End::TimedOut => Err(failed(format!(
            "The analysis took longer than {} s and was stopped (`timeout` in tool.toml changes the limit)",
            limit.as_secs_f64()
        ))),
        End::Cancelled => Err(failed("The analysis was cancelled".to_owned())),
        End::Exited(status) if status.success() => match response {
            Ok(Some(response)) => Ok(Written {
                response,
                log: finished.log,
            }),
            Ok(None) => Err(failed(format!(
                "The program ended without writing a result to {RESPONSE_VARIABLE}"
            ))),
            Err(e) => Err(failed(format!("Cannot read the result: {e}"))),
        },
        End::Exited(status) => {
            let reason = response.ok().flatten().and_then(|r| reported_failure(&r));
            let reason = reason.map_or_else(String::new, |r| format!(": {r}"));
            Err(failed(format!("The program ended with {status}{reason}")))
        }
    }
}

/// uv のコマンド `sub`。`--no-config` は、設計の中や親の `uv.toml`・`.python-version` を読ませないため（`.python-version` には
/// 動かす Python の場所を書けるので、許可していないものが動きうる）。Python のコンパイル済みのコードは一時フォルダのものだけを使わせる
/// （設計に混ぜた `__pycache__` を読ませない）。
fn uv(sub: &str, options: &[&str], script: &str, place: &Path) -> Command {
    let mut command = Command::new("uv");
    command
        .arg(sub)
        .args(["--locked", "--no-config"])
        .args(options)
        .args(["--script", script])
        .env("PYTHONPYCACHEPREFIX", place.join("pycache"))
        .env_remove("PYTHONPATH")
        .env_remove("PYTHONHOME");
    command
}

/// `dir` のスクリプトのロックファイルを作る。`Err` は作れなかった理由。
/// `--no-build` は、許可の前に、ソースから組み立てるパッケージのコードを動かさないため。
pub(super) fn lock(dir: &Path, script: &str) -> Result<(), String> {
    let mut command = Command::new("uv");
    command
        .args(["lock", "--no-config", "--no-build", "--quiet"])
        .args(["--script", script])
        .current_dir(dir);
    match process::run(command, PREPARE_LIMIT, &AtomicBool::new(false)) {
        Ok(finished) => match finished.end {
            End::Exited(status) if status.success() => Ok(()),
            End::Exited(_) => Err(finished.log.trim_end().to_owned()),
            End::TimedOut | End::Cancelled => Err("uv took too long".to_owned()),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(UV_MISSING.to_owned()),
        Err(e) => Err(format!("cannot start uv: {e}")),
    }
}

/// uv で環境をそろえる。
fn prepare(mut command: Command, folder: &Folder, cancel: &AtomicBool) -> Result<(), Failure> {
    command.current_dir(&folder.dir);
    let finished =
        process::run(command, PREPARE_LIMIT, cancel).map_err(|e| cannot_start(folder, &e))?;
    let error = match finished.end {
        End::Exited(status) if status.success() => return Ok(()),
        End::Exited(_) => {
            "uv could not prepare the Python environment (the output of uv is in the log)"
        }
        End::TimedOut => "uv took too long to prepare the Python environment",
        End::Cancelled => "The analysis was cancelled",
    };
    Err(Failure {
        error: error.to_owned(),
        log: finished.log,
    })
}

fn cannot_start(folder: &Folder, e: &io::Error) -> Failure {
    match &folder.program {
        Program::Python(_) if e.kind() == io::ErrorKind::NotFound => Failure::new(UV_MISSING),
        Program::Python(_) => Failure::new(format!("Cannot start uv: {e}")),
        Program::Binary(bin) => Failure::new(format!("Cannot start `{bin}`: {e}")),
    }
}

/// 結果のファイル（書かれていなければ None）。
fn read_response(path: &Path) -> io::Result<Option<String>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    if !path.metadata()?.is_file() {
        return Err(io::Error::other("it is not a regular file"));
    }
    let mut text = String::new();
    let mut file = std::fs::File::open(path)?.take(RESPONSE_LIMIT + 1);
    let read = file.read_to_string(&mut text);
    if file.limit() == 0 {
        let limit = RESPONSE_LIMIT / (1024 * 1024);
        return Err(io::Error::other(format!("it is larger than {limit} MiB")));
    }
    read.map(|_| Some(text))
}
