//! 解析のコードを動かす子のプロセス 1 つ。時間切れと取り消しでは、子が起動したものも（同じプロセスグループごと）止める。
//! 子が終わったときに後ろに残したものも止める。標準出力と標準エラーは、起きた順に混ぜて末尾だけを残す。

use std::collections::VecDeque;
use std::io::{self, Read};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// 残す記録の大きさ。
const LOG_LIMIT: usize = 64 * 1024;

/// 終わったかを見る間隔。
const POLL: Duration = Duration::from_millis(10);

/// 止めたあと、記録を読み終えるのを待つ上限（別のプロセスグループに移った子孫がパイプを持ち続けることがある）。
const LOG_GRACE: Duration = Duration::from_secs(1);

/// 子の終わり方。
#[derive(Debug)]
pub(super) enum End {
    Exited(ExitStatus),
    TimedOut,
    Cancelled,
}

#[derive(Debug)]
pub(super) struct Finished {
    pub(super) end: End,
    /// 標準出力と標準エラーの末尾
    pub(super) log: String,
}

/// `command` を動かし、終わるか、`limit` が過ぎるか、`cancel` が立つまで待つ。`Err` は起動できなかった理由。
pub(super) fn run(
    mut command: Command,
    limit: Duration,
    cancel: &AtomicBool,
) -> io::Result<Finished> {
    #[cfg(unix)]
    command.process_group(0);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let log = Log::default();
    let readers = [
        child.stdout.take().map(|pipe| log.collect(pipe)),
        child.stderr.take().map(|pipe| log.collect(pipe)),
    ];
    let end = wait(&mut child, limit, cancel);
    let grace = Instant::now() + LOG_GRACE;
    while readers.iter().flatten().any(|r| !r.is_finished()) && Instant::now() < grace {
        thread::sleep(POLL);
    }
    Ok(Finished {
        end: end?,
        log: log.text(),
    })
}

/// 子が終わるまで待ち、どの終わり方でも、残ったプロセスグループを止めてから子を回収する。
fn wait(child: &mut Child, limit: Duration, cancel: &AtomicBool) -> io::Result<End> {
    let start = Instant::now();
    let early = loop {
        match has_exited(child) {
            Ok(true) => break None,
            Ok(false) => {}
            Err(e) => {
                stop(child)?;
                return Err(e);
            }
        }
        if cancel.load(Ordering::Relaxed) {
            break Some(End::Cancelled);
        }
        if start.elapsed() >= limit {
            break Some(End::TimedOut);
        }
        thread::sleep(POLL);
    };
    let status = stop(child)?;
    Ok(early.unwrap_or(End::Exited(status)))
}

/// 子が終わったか。回収はしない（回収すると、プロセスグループの番号がほかのものに使われうる）。
#[cfg(unix)]
fn has_exited(child: &mut Child) -> io::Result<bool> {
    use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    Ok(waitid(WaitId::Pid(Pid::from_child(child)), options)?.is_some())
}

#[cfg(not(unix))]
fn has_exited(child: &mut Child) -> io::Result<bool> {
    Ok(child.try_wait()?.is_some())
}

/// 子と、同じプロセスグループに残ったものを止めて、子を回収する。
fn stop(child: &mut Child) -> io::Result<ExitStatus> {
    #[cfg(unix)]
    let _ = rustix::process::kill_process_group(
        rustix::process::Pid::from_child(child),
        rustix::process::Signal::KILL,
    );
    let _ = child.kill();
    child.wait()
}

/// 記録の末尾。
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Tail>>);

#[derive(Default)]
struct Tail {
    bytes: VecDeque<u8>,
    dropped: bool,
}

impl Log {
    /// パイプを最後まで読むスレッド。
    fn collect(&self, mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<()> {
        let log = self.clone();
        thread::spawn(move || {
            let mut chunk = [0; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => log.push(&chunk[..n]),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        })
    }

    fn push(&self, bytes: &[u8]) {
        let mut tail = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        tail.bytes.extend(bytes);
        let over = tail.bytes.len().saturating_sub(LOG_LIMIT);
        if over > 0 {
            tail.bytes.drain(..over);
            tail.dropped = true;
        }
    }

    /// 記録の文字列。前を捨てたなら、途中で切れた最初の行も捨てる。
    fn text(&self) -> String {
        let tail = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let bytes: Vec<u8> = tail.bytes.iter().copied().collect();
        let first_line = bytes.iter().position(|b| *b == b'\n');
        let from = first_line.filter(|_| tail.dropped).map_or(0, |i| i + 1);
        String::from_utf8_lossy(&bytes[from..]).into_owned()
    }
}

#[cfg(all(test, unix))]
mod tests;
