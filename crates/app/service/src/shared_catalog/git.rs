//! git の CLI の呼び出し（取得元の写し = bare リポジトリ）。認証は手元の git の設定（資格情報の保存・SSH の鍵）に任せ、
//! 端末で聞き返させない（`GIT_TERMINAL_PROMPT=0`。GUI から呼んでも止まらない）。

use crate::error::{Result, ServiceError};
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// 共有カタログの git を 1 回呼ぶときの上限。遅い回線での最初の取得を切らないよう、長めに取る。
const GIT_TIMEOUT: Duration = Duration::from_secs(300);

/// git を止めたあと、パイプの読み書きのスレッドが終わるのを待つ上限。
const PIPE_GRACE: Duration = Duration::from_secs(1);

#[derive(Debug, thiserror::Error)]
enum GitError {
    #[error("{0}")]
    Exited(String),
    #[error("{0}")]
    Execution(String),
}

impl From<GitError> for ServiceError {
    fn from(error: GitError) -> Self {
        Self::Data(error.to_string())
    }
}

/// 取得元の写し（`.fune/catalogs/<名前>/repo.git`）。
pub(super) struct Mirror {
    dir: PathBuf,
}

impl Mirror {
    /// 写しを開く（無ければ bare で作る）。
    pub(super) fn open(dir: &Path) -> Result<Self> {
        let mirror = Self {
            dir: dir.to_path_buf(),
        };
        if !dir.join("HEAD").is_file() {
            std::fs::create_dir_all(dir).map_err(|e| io_error(dir, &e))?;
            git(None, &["init", "--quiet", "--bare", &path_arg(dir)], None)?;
        }
        Ok(mirror)
    }

    /// `rev`（ブランチ・タグ・commit。None は既定のブランチ）を取得元から取り、解決した commit（完全な形）を返す。
    pub(super) fn resolve(&self, url: &str, rev: Option<&str>) -> Result<String> {
        let url = operand(url)?;
        let target = operand(rev.unwrap_or("HEAD"))?;
        let fetched = match self.run(&["fetch", "--quiet", "--no-tags", "--force", url, target]) {
            Ok(_) => "FETCH_HEAD",
            // commit を直に取れない取得元もあるので、ブランチとタグをまとめて取ってから引く
            Err(GitError::Exited(_)) if rev.is_some_and(looks_like_commit) => {
                self.fetch_all(url)?;
                target
            }
            Err(e) => return Err(e.into()),
        };
        Ok(self.commit_of(fetched)?)
    }

    /// commit が写しに無ければ取得元から取る。
    pub(super) fn ensure(&self, url: &str, commit: &str) -> Result<()> {
        let url = operand(url)?;
        let commit = operand(commit)?;
        match self.commit_of(commit) {
            Ok(_) => return Ok(()),
            Err(GitError::Exited(_)) => (),
            Err(error) => return Err(error.into()),
        }
        match self.run(&["fetch", "--quiet", "--no-tags", "--force", url, commit]) {
            Ok(_) => (),
            Err(GitError::Exited(_)) => self.fetch_all(url)?,
            Err(error) => return Err(error.into()),
        }
        match self.commit_of(commit) {
            Ok(_) => Ok(()),
            Err(GitError::Exited(_)) => Err(ServiceError::Data(format!(
                "Commit `{commit}` in catalog.lock is not in the source {url}"
            ))),
            Err(error) => Err(error.into()),
        }
    }

    /// commit の中の `dir` の下のファイル（ディレクトリの下も。`<dir>/<パス>`, 本文）。ディレクトリが無ければ空。
    pub(super) fn files_in(&self, commit: &str, dir: &str) -> Result<Vec<(String, Vec<u8>)>> {
        let commit = operand(commit)?;
        let listing = self.run(&["ls-tree", "-r", "-z", commit, "--", &format!("{dir}/")])?;
        let mut blobs: Vec<(String, String)> = Vec::new();
        for entry in listing.split(|b| *b == 0).filter(|e| !e.is_empty()) {
            let entry = String::from_utf8_lossy(entry);
            let Some((meta, path)) = entry.split_once('\t') else {
                continue;
            };
            let mut meta = meta.split(' ');
            let (Some(_mode), Some("blob"), Some(oid)) = (meta.next(), meta.next(), meta.next())
            else {
                continue;
            };
            blobs.push((path.to_owned(), oid.to_owned()));
        }
        if blobs.is_empty() {
            return Ok(Vec::new());
        }
        let input: String = blobs.iter().map(|(_, oid)| format!("{oid}\n")).collect();
        let out = git(
            Some(&self.dir),
            &["cat-file", "--batch"],
            Some(input.as_bytes()),
        )?;
        let contents = split_batch(&out)?;
        Ok(blobs.into_iter().map(|(p, _)| p).zip(contents).collect())
    }

    // 呼び出し元で git に渡せる値か確かめた rev（または FETCH_HEAD）を解決する。
    fn commit_of(&self, rev: &str) -> Result<String, GitError> {
        let out = self.run(&[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ])?;
        Ok(String::from_utf8_lossy(&out).trim().to_owned())
    }

    fn fetch_all(&self, url: &str) -> Result<(), GitError> {
        let refs = ["+refs/heads/*:refs/heads/*", "+refs/tags/*:refs/tags/*"];
        let mut args = vec!["fetch", "--quiet", "--force", url];
        args.extend(refs);
        self.run(&args).map(|_| ())
    }

    fn run(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        git(Some(&self.dir), args, None)
    }
}

/// fune.toml・catalog.lock から来た取得元・rev・commit を git に渡せるか。`-` で始まるものは git がオプションと読むので断る
/// （`--upload-pack=…` などで手元のコマンドを動かされないように）。
fn operand(value: &str) -> Result<&str> {
    if value.starts_with('-') {
        return Err(ServiceError::Data(format!(
            "Cannot pass `{value}` to git because it starts with `-` (shared catalog git, rev or commit)"
        )));
    }
    Ok(value)
}

/// 16 進数の commit（短縮を含む）に見えるか。
fn looks_like_commit(rev: &str) -> bool {
    (7..=64).contains(&rev.len()) && rev.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `cat-file --batch` の出力（`<oid> blob <大きさ>\n<本文>\n` の繰り返し）→ 本文の列。
fn split_batch(out: &[u8]) -> Result<Vec<Vec<u8>>> {
    let bad = || ServiceError::Data("Cannot read the output of git cat-file".into());
    let mut rest = out;
    let mut contents = Vec::new();
    while !rest.is_empty() {
        let end = rest.iter().position(|b| *b == b'\n').ok_or_else(bad)?;
        let header = String::from_utf8_lossy(&rest[..end]);
        let size: usize = header
            .rsplit(' ')
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(bad)?;
        let body = rest.get(end + 1..end + 1 + size).ok_or_else(bad)?;
        contents.push(body.to_vec());
        rest = rest.get(end + 2 + size..).unwrap_or_default();
    }
    Ok(contents)
}

/// `git [--git-dir <dir>] <args>` を実行して標準出力を返す（失敗は標準エラーの文）。
fn git(dir: Option<&Path>, args: &[&str], stdin: Option<&[u8]>) -> Result<Vec<u8>, GitError> {
    run_git(Command::new("git"), dir, args, stdin, GIT_TIMEOUT)
}

fn run_git(
    mut cmd: Command,
    dir: Option<&Path>,
    args: &[&str],
    stdin: Option<&[u8]>,
    timeout: Duration,
) -> Result<Vec<u8>, GitError> {
    #[cfg(unix)]
    cmd.process_group(0);
    if let Some(dir) = dir {
        cmd.arg("--git-dir").arg(dir);
    }
    cmd.args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = cmd
        .spawn()
        .map_err(|e| GitError::Execution(format!("Cannot run git (install git): {e}")))?;
    let command = args.first().copied().unwrap_or_default();
    collect_git_output(child, command, stdin, timeout)
}

fn collect_git_output(
    mut child: Child,
    command: &str,
    stdin: Option<&[u8]>,
    timeout: Duration,
) -> Result<Vec<u8>, GitError> {
    let deadline = Instant::now() + timeout;
    // 標準入力と出力を同時に処理して、互いのパイプが詰まるのを防ぐ。
    // 別セッションの子孫がパイプを持ち続けても呼び出しを戻せるよう、読み書きは scope ではなく切り離せるスレッドで行う。
    let mut input = child.stdin.take();
    let output = child.stdout.take();
    let errors = child.stderr.take();
    let bytes = stdin.map(<[u8]>::to_vec);
    let writer = thread::spawn(move || match (bytes, input.as_mut()) {
        (Some(bytes), Some(pipe)) => pipe.write_all(&bytes),
        _ => Ok(()),
    });
    let stdout = thread::spawn(move || read_pipe(output));
    let stderr = thread::spawn(move || read_pipe(errors));
    let status = wait_for_git(&mut child, deadline, || {
        writer.is_finished() && stdout.is_finished() && stderr.is_finished()
    });
    if !matches!(status, Ok(Some(_))) {
        stop_git(&mut child);
        wait_for_pipes(|| writer.is_finished() && stdout.is_finished() && stderr.is_finished());
    }
    let written = join_pipe(writer, "write to git");
    let output = join_pipe(stdout, "read git stdout");
    let errors = join_pipe(stderr, "read git stderr");

    let status = status
        .map_err(|e| GitError::Execution(format!("Cannot wait for git to finish: {e}")))?
        .ok_or_else(|| GitError::Execution(format!("git {command} timed out after {timeout:?}")))?;
    written?;
    let errors = errors?;
    if !status.success() {
        let stderr = String::from_utf8_lossy(&errors);
        return Err(GitError::Exited(format!(
            "git {command} failed: {}",
            stderr.trim()
        )));
    }
    output
}

/// git を止めたあと、パイプのスレッドが終わるのを `PIPE_GRACE` だけ待つ（プロセスグループを抜けた子孫が持つパイプは待たない）。
fn wait_for_pipes(done: impl Fn() -> bool) {
    let end = Instant::now() + PIPE_GRACE;
    while Instant::now() < end && !done() {
        thread::sleep(Duration::from_millis(10));
    }
}

fn read_pipe(pipe: Option<impl Read>) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe {
        pipe.read_to_end(&mut bytes)?;
    }
    Ok(bytes)
}

/// 終わったスレッドの結果を取る。終わっていなければ（別セッションの子孫がパイプを持つ）待たずに手放す。
fn join_pipe<T>(thread: JoinHandle<io::Result<T>>, action: &str) -> Result<T, GitError> {
    if !thread.is_finished() {
        return Err(GitError::Execution(format!(
            "Cannot {action}: another process still holds the pipe"
        )));
    }
    thread
        .join()
        .map_err(|_| GitError::Execution(format!("Cannot {action}")))?
        .map_err(|e| GitError::Execution(format!("Cannot {action}: {e}")))
}

fn wait_for_git(
    child: &mut Child,
    deadline: Instant,
    pipes_drained: impl Fn() -> bool,
) -> io::Result<Option<ExitStatus>> {
    loop {
        // 子孫がパイプを持つ間は git を回収せず、期限に達したときに同じプロセスグループを止める。
        if pipes_drained()
            && let Some(status) = child.try_wait()?
        {
            return Ok(Some(status));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(None);
        }
        thread::sleep(remaining.min(Duration::from_millis(10)));
    }
}

fn stop_git(child: &mut Child) {
    #[cfg(unix)]
    let _ = rustix::process::kill_process_group(
        rustix::process::Pid::from_child(child),
        rustix::process::Signal::KILL,
    );
    let _ = child.kill();
    let _ = child.wait();
}

fn path_arg(path: &Path) -> String {
    path.display().to_string()
}

pub(super) fn io_error(path: &Path, e: &std::io::Error) -> ServiceError {
    ServiceError::Data(format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn assert_git_times_out(after_spawning: &str, stdin: Option<&[u8]>) {
        use std::os::unix::fs::PermissionsExt;
        use std::time::Instant;

        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join("git");
        std::fs::write(
            &git,
            format!("#!/bin/sh\n(sleep 1; touch survived) &\n{after_spawning}\n"),
        )
        .unwrap();
        std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut cmd = Command::new(git);
        cmd.current_dir(dir.path());

        let start = Instant::now();
        let error = run_git(cmd, None, &["fetch"], stdin, Duration::from_millis(200))
            .unwrap_err()
            .to_string();
        assert!(error.contains("git fetch timed out after 200ms"), "{error}");
        assert!(start.elapsed() < Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(1100).saturating_sub(start.elapsed()));
        assert!(!dir.path().join("survived").exists());
    }

    #[cfg(unix)]
    #[test]
    fn times_out_git_and_its_child() {
        assert_git_times_out("wait", None);
    }

    #[cfg(unix)]
    #[test]
    fn times_out_pipes_left_open_by_a_descendant_after_git_exits() {
        assert_git_times_out("exit 0", Some(&vec![0; 1024 * 1024]));
    }

    #[cfg(unix)]
    #[test]
    fn timeout_is_returned_even_if_a_detached_descendant_holds_the_pipes() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join("git");
        // 別セッションの孫がパイプを持ったまま残る（プロセスグループの停止では止まらない）。
        std::fs::write(&git, "#!/bin/sh\nsetsid sleep 4 &\nsleep 30\n").unwrap();
        std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o700)).unwrap();
        let start = Instant::now();
        let error = run_git(
            Command::new(git),
            None,
            &["fetch"],
            None,
            Duration::from_millis(200),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("timed out"), "{error}");
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "returned after {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn splits_cat_file_batch_output() {
        let out = b"aaa blob 3\nabc\nbbb blob 0\n\nccc blob 2\nx\n\n";
        let parts = split_batch(out).unwrap();
        assert_eq!(parts, [b"abc".to_vec(), Vec::new(), b"x\n".to_vec()]);
        assert!(split_batch(b"aaa blob 9\nabc\n").is_err());
        assert!(looks_like_commit("0123abc") && !looks_like_commit("v1.0"));
        assert!(operand("--upload-pack=touch x").is_err() && operand("file:///r").is_ok());
    }
}
