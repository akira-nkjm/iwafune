//! プロセス間の書き込みロック（`.fune/lock`）。
//!
//! ロックファイルを開き、OS のファイルロック（`File::try_lock`）を取れたプロセスだけが書く。
//! ロックは持ち主のファイル記述子に付くので、持っている間は奪われず、プロセスが落ちれば
//! OS が解く（時間による残骸の判定はしない）。ファイル自体は消さない
//! （消すと、後から取った持ち主のロックを消す競合になる）。中身は人が見るための pid だけ。

use crate::error::StoreError;
use crate::layout::WORK_DIR;
use std::fs;
use std::fs::TryLockError;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// 書き込みロック。持っている間だけ有効（`Drop` でファイルを閉じると OS が解く）。
#[derive(Debug)]
pub struct ProjectLock {
    _file: fs::File,
}

impl ProjectLock {
    /// ロックを取る。`wait` の間は取れるまで待つ。
    pub fn acquire(root: &Path, wait: Duration) -> Result<Self, StoreError> {
        let dir = root.join(WORK_DIR);
        fs::create_dir_all(&dir).map_err(|e| StoreError::io(&dir, e))?;
        let path = dir.join("lock");
        let start = Instant::now();
        loop {
            let mut file = open_lock_file(&path)?;
            match file.try_lock() {
                Ok(()) => {
                    // 中身は人が見るためだけのもの（書けなくてもロックは有効）。
                    let _ = file.set_len(0);
                    let _ = writeln!(file, "pid {}", std::process::id());
                    return Ok(Self { _file: file });
                }
                Err(TryLockError::WouldBlock) => {
                    if start.elapsed() >= wait {
                        return Err(StoreError::Locked {
                            lock: path.display().to_string(),
                        });
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(TryLockError::Error(e)) => return Err(StoreError::io(&path, e)),
            }
        }
    }
}

/// ロックファイルを開く。Unix ではシンボリックリンクを辿らない（`.fune/lock` が外のファイルを指していても、
/// ロックのために開いて中身を切り詰めない。リンクだと開けずに誤りになる）。
fn open_lock_file(path: &PathBuf) -> Result<fs::File, StoreError> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
    }
    options.open(path).map_err(|e| StoreError::io(path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn second_lock_waits_then_fails() {
        let dir = tempfile::tempdir().unwrap();
        let first = ProjectLock::acquire(dir.path(), Duration::ZERO).unwrap();
        let second = ProjectLock::acquire(dir.path(), Duration::from_millis(50));
        assert!(matches!(second, Err(StoreError::Locked { .. })));
        drop(first);
        assert!(ProjectLock::acquire(dir.path(), Duration::ZERO).is_ok());
    }

    /// 持ち主が生きている間は、ファイルが古く見えても奪われない（#696）。
    #[test]
    fn live_lock_is_not_taken_over_when_old() {
        let dir = tempfile::tempdir().unwrap();
        let first = ProjectLock::acquire(dir.path(), Duration::ZERO).unwrap();
        let path = dir.path().join(WORK_DIR).join("lock");
        let old = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let second = ProjectLock::acquire(dir.path(), Duration::ZERO);
        assert!(matches!(second, Err(StoreError::Locked { .. })));
        drop(first);
    }

    /// 後から取った持ち主のロックを、先の持ち主の `Drop` が消さない（#696）。
    #[test]
    fn drop_does_not_release_a_successor() {
        let dir = tempfile::tempdir().unwrap();
        let first = ProjectLock::acquire(dir.path(), Duration::ZERO).unwrap();
        // 先の持ち主のファイルが（外から）消されて、後継が取り直した状況。
        let path = dir.path().join(WORK_DIR).join("lock");
        fs::remove_file(&path).unwrap();
        let second = ProjectLock::acquire(dir.path(), Duration::ZERO).unwrap();
        drop(first);
        let third = ProjectLock::acquire(dir.path(), Duration::ZERO);
        assert!(matches!(third, Err(StoreError::Locked { .. })));
        drop(second);
    }

    /// `.fune/lock` が外のファイルへのシンボリックリンクでも、ロックの取得はそのファイルを書き換えない（#727）。
    #[cfg(unix)]
    #[test]
    fn a_symlinked_lock_file_does_not_truncate_its_target() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let precious = outside.path().join("precious");
        fs::write(&precious, "PRECIOUS DESIGN DATA").unwrap();
        let work = dir.path().join(WORK_DIR);
        fs::create_dir_all(&work).unwrap();
        std::os::unix::fs::symlink(&precious, work.join("lock")).unwrap();
        let _ = ProjectLock::acquire(dir.path(), Duration::ZERO);
        assert_eq!(
            fs::read_to_string(&precious).unwrap(),
            "PRECIOUS DESIGN DATA"
        );
    }

    /// 落ちたプロセスの残骸（古いファイルだけが残り、OS のロックは無い）は取り直せる。
    #[test]
    fn leftover_file_of_a_dead_process_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join(WORK_DIR);
        fs::create_dir_all(&work).unwrap();
        let path = work.join("lock");
        fs::write(&path, "pid 1\n").unwrap();
        let old = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert!(ProjectLock::acquire(dir.path(), Duration::ZERO).is_ok());
    }

    /// 取れないままの待ちは、上限で終わる（削除に失敗する残骸でも回り続けない）。
    #[test]
    fn wait_is_bounded_while_held() {
        let dir = tempfile::tempdir().unwrap();
        let _first = ProjectLock::acquire(dir.path(), Duration::ZERO).unwrap();
        let t = Instant::now();
        let r = ProjectLock::acquire(dir.path(), Duration::from_millis(100));
        assert!(matches!(r, Err(StoreError::Locked { .. })));
        assert!(t.elapsed() < Duration::from_secs(5));
    }
}
