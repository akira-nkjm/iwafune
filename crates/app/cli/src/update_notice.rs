//! 普通のコマンドで新しい版を知らせる（標準エラーに 1 行）。確認は 1 日に 1 回まで、結果はキャッシュに残す。
//!
//! 知らせるのは、前回までに見つけた版（キャッシュ）。確認そのものは別のスレッドで行い、コマンドの終わりに
//! 少しだけ待つ。失敗しても何も出さず、終了コードも変えない。
//! 確認も知らせもしない: 標準エラーが端末でない・`CI` がある・`FUNE_NO_UPDATE_CHECK` がある・コンテナ・
//! `fune self-update` 自身・`--json`・beta のビルド（`fune-beta` が `fune self-update` を案内すると、普段の `fune` が更新されてしまう）。

use crate::args::Command;
use fune_service::self_update::notice;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

/// コマンドの終わりに確認を待つ時間の上限。
const WAIT: Duration = Duration::from_secs(2);

/// 確認の環境（止める条件の判定に使う）。テストでは差し替える。
pub struct Env {
    pub stderr_is_terminal: bool,
    pub ci: bool,
    pub opted_out: bool,
    pub container: bool,
    /// beta のビルド（ビルド時に `FUNE_DISPLAY_VERSION` が渡されたもの。`args.rs` の `DISPLAY_VERSION` と同じ見分け方）。
    pub beta: bool,
}

impl Env {
    /// 実行中の環境から判定材料を集める。標準エラーが端末か、環境変数 `CI` と `FUNE_NO_UPDATE_CHECK` があるか（値は見ず、あるかどうかだけ）、
    /// コンテナの目印（`/.dockerenv`・`/run/.containerenv`）があるか、ビルド時に `FUNE_DISPLAY_VERSION` が渡された beta のビルドかを調べる。
    pub fn system() -> Self {
        let set = |name: &str| std::env::var_os(name).is_some();
        Self {
            stderr_is_terminal: std::io::IsTerminal::is_terminal(&std::io::stderr()),
            ci: set("CI"),
            opted_out: set("FUNE_NO_UPDATE_CHECK"),
            container: std::path::Path::new("/.dockerenv").exists()
                || std::path::Path::new("/run/.containerenv").exists(),
            beta: option_env!("FUNE_DISPLAY_VERSION").is_some(),
        }
    }
}

/// 確認と知らせをしてよいか。
pub fn enabled(command: &Command, json: bool, env: &Env) -> bool {
    !json
        && !matches!(command, Command::SelfUpdate { .. })
        && env.stderr_is_terminal
        && !env.ci
        && !env.opted_out
        && !env.container
        && !env.beta
}

/// 進行中の確認。
pub struct Pending {
    done: mpsc::Receiver<()>,
}

impl Pending {
    /// コマンドの終わりに、確認が終わるのを少しだけ待つ（終わらなければ捨てる。次回に回す）。
    pub fn finish(self) {
        let _ = self.done.recv_timeout(WAIT);
    }
}

/// 知らせを出し、間隔が過ぎていれば確認を始める。
pub fn start(command: &Command, json: bool) -> Option<Pending> {
    start_with(
        command,
        json,
        &Env::system(),
        notice::cache_file().ok(),
        &|file, now| {
            notice::refresh(file, now);
        },
    )
}

fn start_with(
    command: &Command,
    json: bool,
    env: &Env,
    file: Option<PathBuf>,
    refresh: &'static (dyn Fn(&std::path::Path, SystemTime) + Sync),
) -> Option<Pending> {
    if !enabled(command, json, env) {
        return None;
    }
    let file = file?;
    if let Some(n) = notice::pending(&file, env!("CARGO_PKG_VERSION")) {
        eprintln!(
            "fune {} is available (you have {}). Run `fune self-update` to update.",
            n.latest, n.current
        );
    }
    // 試行の記録（`begin`）は別のスレッドの中で行う。スレッドを作れなかったときは何も記録しないので、次の起動でやり直せる。
    let (tx, done) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            let now = SystemTime::now();
            if notice::begin(&file, now) {
                refresh(&file, now);
            }
            let _ = tx.send(());
        })
        .ok()?;
    Some(Pending { done })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn terminal() -> Env {
        Env {
            stderr_is_terminal: true,
            ci: false,
            opted_out: false,
            container: false,
            beta: false,
        }
    }

    #[test]
    fn plain_terminal_is_enabled() {
        assert!(enabled(&Command::Status, false, &terminal()));
    }

    #[test]
    fn disabled_for_pipes_ci_opt_out_container_json_and_self_update() {
        let cmd = Command::Status;
        for env in [
            Env {
                stderr_is_terminal: false,
                ..terminal()
            },
            Env {
                ci: true,
                ..terminal()
            },
            Env {
                opted_out: true,
                ..terminal()
            },
            Env {
                container: true,
                ..terminal()
            },
            Env {
                beta: true,
                ..terminal()
            },
        ] {
            assert!(!enabled(&cmd, false, &env));
        }
        assert!(!enabled(&cmd, true, &terminal()));
        let update = Command::SelfUpdate {
            check: false,
            version: None,
        };
        assert!(!enabled(&update, false, &terminal()));
    }

    #[test]
    fn disabled_means_no_lookup() {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let dir = tempfile::tempdir().unwrap();
        let env = Env {
            ci: true,
            ..terminal()
        };
        let pending = start_with(
            &Command::Status,
            false,
            &env,
            Some(dir.path().join("update-check")),
            &|_, _| {
                CALLS.fetch_add(1, Ordering::SeqCst);
            },
        );
        assert!(pending.is_none());
        assert_eq!(CALLS.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn due_lookup_runs_once_and_finish_waits_for_it() {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let dir = tempfile::tempdir().unwrap();
        let pending = start_with(
            &Command::Status,
            false,
            &terminal(),
            Some(dir.path().join("update-check")),
            &|_, _| {
                CALLS.fetch_add(1, Ordering::SeqCst);
            },
        )
        .unwrap();
        pending.finish();
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
    }
}
