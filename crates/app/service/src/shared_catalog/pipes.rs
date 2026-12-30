//! git のパイプを読み書きするスレッドと、その数の上限。
//!
//! git をタイムアウトで止めても、プロセスグループを抜けた子孫がパイプを持ち続けると、読み書きのスレッドは終わらない。
//! 呼び出しを戻すためにそのスレッドは切り離すので、スレッドとパイプの記述子がプロセス（`fune gui`）に残る。
//! 取得のやり直しで際限なく増えないよう、プロジェクトごとに残っている数を数え、上限に達したら次の git を断る。

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

/// git を 1 回呼ぶときに使うスレッドの数（標準入力・標準出力・標準エラー）。
const PER_CALL: usize = 3;

/// 1 つのプロジェクトで同時に生きていてよいスレッドの数。
const LIMIT: usize = 4 * PER_CALL;

/// プロジェクト（根のディレクトリ）ごとの、生きているスレッドの数。
static PROJECTS: LazyLock<Mutex<BTreeMap<PathBuf, PipeThreads>>> = LazyLock::new(Mutex::default);

/// 1 つのプロジェクトの、生きているスレッドの数。git は `ProjectLock` の下で 1 つずつ呼ぶので、
/// 呼ぶ前に生きているものは、前の呼び出しが切り離したもの。
#[derive(Clone, Default)]
pub(super) struct PipeThreads(Arc<AtomicUsize>);

/// 生きているスレッド 1 本。スレッドが終わると数から外れる。
struct Live(Arc<AtomicUsize>);

impl Drop for Live {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl PipeThreads {
    /// プロジェクトの数（同じ `root` は同じ数を指す）。
    pub(super) fn of_project(root: &Path) -> Self {
        PROJECTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(root.to_path_buf())
            .or_default()
            .clone()
    }

    /// git をもう 1 回呼べるか。前の呼び出しのスレッドが残りすぎていれば誤り。
    pub(super) fn ensure_room(&self, command: &str) -> Result<(), String> {
        let left = self.0.load(Ordering::Relaxed);
        if left + PER_CALL <= LIMIT {
            return Ok(());
        }
        Err(format!(
            "Cannot run git {command}: earlier git commands for this project left {left} pipes open because a process they started is still running. End that process or restart fune"
        ))
    }

    /// 標準入力に書くスレッド。
    pub(super) fn write(
        &self,
        pipe: Option<impl Write + Send + 'static>,
        bytes: Option<Vec<u8>>,
    ) -> JoinHandle<io::Result<()>> {
        self.spawn(move || match (bytes, pipe) {
            (Some(bytes), Some(mut pipe)) => pipe.write_all(&bytes),
            _ => Ok(()),
        })
    }

    /// 標準出力・標準エラーを最後まで読むスレッド。
    pub(super) fn read(
        &self,
        pipe: Option<impl Read + Send + 'static>,
    ) -> JoinHandle<io::Result<Vec<u8>>> {
        self.spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                pipe.read_to_end(&mut bytes)?;
            }
            Ok(bytes)
        })
    }

    fn spawn<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> io::Result<T> + Send + 'static,
    ) -> JoinHandle<io::Result<T>> {
        self.0.fetch_add(1, Ordering::Relaxed);
        let live = Live(self.0.clone());
        thread::spawn(move || {
            let _live = live;
            work()
        })
    }
}

/// 終わったスレッドの結果を取る。終わっていなければ（別セッションの子孫がパイプを持つ）待たずに手放す。
pub(super) fn join<T>(thread: JoinHandle<io::Result<T>>, action: &str) -> Result<T, String> {
    if !thread.is_finished() {
        return Err(format!(
            "Cannot {action}: another process still holds the pipe"
        ));
    }
    thread
        .join()
        .map_err(|_| format!("Cannot {action}"))?
        .map_err(|e| format!("Cannot {action}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// 残ったスレッドが上限に達したプロジェクトだけを断り、スレッドが終われば、また呼べる（#755）。
    #[test]
    fn a_project_with_too_many_left_threads_is_refused_until_they_end() {
        let root = tempfile::tempdir().unwrap();
        let threads = PipeThreads::of_project(root.path());
        let mut writers = Vec::new();
        while threads.ensure_room("fetch").is_ok() {
            assert!(writers.len() < LIMIT, "the limit is never reached");
            let (reader, writer) = io::pipe().unwrap();
            drop(threads.read(Some(reader)));
            writers.push(writer);
        }
        let error = PipeThreads::of_project(root.path())
            .ensure_room("fetch")
            .unwrap_err();
        assert!(error.contains("Cannot run git fetch"), "{error}");
        assert!(
            PipeThreads::of_project(&root.path().join("other"))
                .ensure_room("fetch")
                .is_ok()
        );

        drop(writers);
        let end = Instant::now() + Duration::from_secs(5);
        while threads.ensure_room("fetch").is_err() {
            assert!(Instant::now() < end, "the ended threads are still counted");
            thread::sleep(Duration::from_millis(5));
        }
    }
}
