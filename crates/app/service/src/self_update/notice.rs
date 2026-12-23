//! 普通のコマンドで「新しい版が出ています」と知らせるための確認と記憶。
//!
//! 確認は 1 日に 1 回まで。結果（確かめた時刻と最新の版）はユーザーのキャッシュの `update-check` に残す。
//! 確認に失敗しても時刻は残す（ネットワークが無い環境で毎回待たないため）。
//! 知らせを出すかどうか（端末か・CI か・止める設定か）は CLI が決める。ここは確認とキャッシュだけ。

use super::version::Version;
use super::{asset, repository};
use crate::error::Result;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// 確認の間隔。
const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// 問い合わせの制限時間（秒）。
const TIMEOUT_SECS: u32 = 3;
/// キャッシュのファイル名。
const FILE: &str = "update-check";

/// 知らせる内容。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// 実行中の版
    pub current: String,
    /// 最新の版
    pub latest: String,
}

/// 確認の記録のファイル（ユーザーのキャッシュ。データのキャッシュの親）。
pub fn cache_file() -> Result<PathBuf> {
    let data = crate::data::cache_dir()?;
    // `IWAFUNE_DATA_DIR` で場所を指定したときは、その親には書かない（指定したディレクトリの中だけを使う）
    let overridden = std::env::var_os("IWAFUNE_DATA_DIR").is_some_and(|d| !d.is_empty());
    let dir = match data.parent() {
        Some(parent) if !overridden => parent.to_path_buf(),
        _ => data,
    };
    Ok(dir.join(FILE))
}

/// 記録: 確かめた時刻（UNIX 秒）と、見つけた最新の版（確認に失敗したときは無し）。
struct Record {
    at: u64,
    latest: Option<Version>,
}

fn read(file: &Path) -> Option<Record> {
    // 通常のファイルだけ読む（FIFO などの特殊ファイルで、読み取りが止まらないように）
    if !std::fs::metadata(file).ok()?.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let mut lines = text.lines();
    let at = lines.next()?.trim().parse().ok()?;
    let latest = lines.next().and_then(|l| Version::parse(l.trim()).ok());
    Some(Record { at, latest })
}

/// 記録を書く。成功したら true。
fn write(file: &Path, record: &Record) -> bool {
    use std::io::Write;
    let body = format!(
        "{}\n{}\n",
        record.at,
        record.latest.map(|v| v.to_string()).unwrap_or_default()
    );
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // 同じディレクトリの一時ファイルに書いてから置き換える（並行するコマンドが書きかけを読まない）。
    // 一時ファイルは新規作成だけ許す（`create_new`）ので、同名の symlink があっても辿らない。
    // 名前は PID と時刻で一意にし、既存のパスは消さない（作れなければ記録しない）
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let tmp = file.with_extension(format!("tmp{}-{nanos}", std::process::id()));
    let Ok(mut f) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
    else {
        return false;
    };
    // ここから先の一時ファイルは自分が作ったものなので、失敗したら片付ける
    let written = f.write_all(body.as_bytes()).is_ok();
    drop(f);
    let saved = written && std::fs::rename(&tmp, file).is_ok();
    if !saved {
        let _ = std::fs::remove_file(&tmp);
    }
    saved
}

fn unix(now: SystemTime) -> u64 {
    now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// 記録にある最新の版が、実行中の版より新しければ知らせる内容を返す。
pub fn pending(file: &Path, current: &str) -> Option<Notice> {
    let current_version = Version::parse(current).ok()?;
    let latest = read(file)?.latest?;
    (latest > current_version).then(|| Notice {
        current: current_version.to_string(),
        latest: latest.to_string(),
    })
}

/// 前回の確認から間隔が過ぎているか（記録が無い・読めない・記録が 1 日より先の時刻のときも確認する）。
pub fn is_due(file: &Path, now: SystemTime) -> bool {
    match read(file) {
        // 時計が少し戻っても 1 日は待つ。記録が 1 日より先の時刻なら壊れているとみて確認する
        Some(r) => match unix(now).checked_sub(r.at) {
            Some(elapsed) => elapsed >= INTERVAL.as_secs(),
            None => r.at - unix(now) > INTERVAL.as_secs(),
        },
        None => true,
    }
}

/// 確認する番なら、試行の時刻を**通信の前に**記録して true を返す（記録できなければ false）（見つけていた版は残す）。
/// 通信が遅くてプロセスが先に終わっても、次の確認は 1 日後になる。並行するコマンドも、先に記録した側だけが確認する。
pub fn begin(file: &Path, now: SystemTime) -> bool {
    if !is_due(file, now) {
        return false;
    }
    // 記録できないときは確認しない（毎回確認して待つことになるため）
    write(
        file,
        &Record {
            at: unix(now),
            latest: read(file).and_then(|r| r.latest),
        },
    )
}

/// 最新のリリースを問い合わせて記録する。`begin` が true を返した同じ時刻 `now` で呼ぶ。失敗は黙って記録だけする（呼び出し側へは返さない）。
pub fn refresh(file: &Path, now: SystemTime) {
    refresh_with(file, now, &|url| {
        crate::fetch::text_within(url, TIMEOUT_SECS)
    });
}

/// [`refresh`]（取得を渡す。テスト用）。`begin` が true を返した同じ時刻 `now` で呼ぶ。
pub fn refresh_with(file: &Path, now: SystemTime, fetch: &dyn Fn(&str) -> Result<String>) {
    let latest = asset::latest_api_url(repository())
        .and_then(|url| fetch(&url))
        .ok()
        .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok())
        .and_then(|json| json.get("tag_name")?.as_str().map(str::to_owned))
        .and_then(|tag| Version::parse(&tag).ok());
    // 自分の試行（`begin` が記録した時刻）がまだ現行のときだけ書く。長く止まっていた古い試行が、
    // 後から始まった試行の結果を上書きしない。
    let current = read(file);
    if current.as_ref().map(|r| r.at) != Some(unix(now)) {
        return;
    }
    // 失敗したときは、前に見つけた版を消さない
    let latest = latest.or_else(|| current.and_then(|r| r.latest));
    let _ = write(
        file,
        &Record {
            at: unix(now),
            latest,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ServiceError;

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    /// `begin` してから問い合わせる（本物の流れ）。
    fn lookup(file: &Path, secs: u64, fetch: &dyn Fn(&str) -> Result<String>) {
        if begin(file, at(secs)) {
            refresh_with(file, at(secs), fetch);
        }
    }

    fn release(tag: &str) -> impl Fn(&str) -> Result<String> {
        let body = format!(r#"{{"tag_name":"{tag}"}}"#);
        move |_| Ok(body.clone())
    }

    #[test]
    fn newer_release_is_pending_and_checked_once_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sub/update-check");
        assert!(is_due(&file, at(1000)));
        lookup(&file, 1000, &release("v0.13.0"));
        let notice = pending(&file, "0.12.0").unwrap();
        assert_eq!(
            (notice.current.as_str(), notice.latest.as_str()),
            ("0.12.0", "0.13.0")
        );
        assert!(!is_due(&file, at(1000 + 3600)));
        assert!(is_due(&file, at(1000 + 24 * 3600)));
    }

    #[test]
    fn nothing_is_pending_when_current_or_ahead() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("update-check");
        lookup(&file, 5, &release("0.12.0"));
        assert_eq!(pending(&file, "0.12.0"), None);
        assert_eq!(pending(&file, "0.13.0-dev"), None);
    }

    #[test]
    fn failure_is_silent_and_not_retried_until_due() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("update-check");
        let fail = |_: &str| -> Result<String> { Err(ServiceError::Data("offline".into())) };
        lookup(&file, 10, &fail);
        assert_eq!(pending(&file, "0.12.0"), None);
        assert!(!is_due(&file, at(20)));
        let called = std::cell::Cell::new(false);
        lookup(&file, 10 + 24 * 3600, &|_: &str| {
            called.set(true);
            Ok("not json".to_owned())
        });
        assert!(called.get());
        assert_eq!(pending(&file, "0.12.0"), None);
    }

    #[test]
    fn begin_claims_the_day_before_any_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("update-check");
        lookup(&file, 0, &release("0.13.0"));
        assert!(begin(&file, at(24 * 3600)));
        assert!(!begin(&file, at(24 * 3600 + 1)));
        // the version found earlier survives, even when the lookup then fails
        assert!(pending(&file, "0.12.0").is_some());
        refresh_with(&file, at(24 * 3600), &|_: &str| -> Result<String> {
            Err(ServiceError::Data("offline".into()))
        });
        assert!(pending(&file, "0.12.0").is_some());
    }

    #[test]
    fn clock_going_back_waits_but_far_future_record_is_due() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("update-check");
        lookup(&file, 1_000_000, &release("0.13.0"));
        assert!(!is_due(&file, at(1_000_000 - 3600)));
        assert!(is_due(&file, at(1_000_000 - 2 * 24 * 3600)));
    }

    #[cfg(unix)]
    #[test]
    fn a_stale_attempt_does_not_overwrite_a_newer_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("update-check");
        assert!(begin(&file, at(0)));
        // a later attempt claims the next day and finishes first
        assert!(begin(&file, at(24 * 3600)));
        refresh_with(&file, at(24 * 3600), &release("0.14.0"));
        // the first attempt wakes up late and must not write
        refresh_with(&file, at(0), &release("0.13.0"));
        assert_eq!(pending(&file, "0.12.0").unwrap().latest, "0.14.0");
    }

    #[cfg(unix)]
    #[test]
    fn special_file_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("update-check");
        std::fs::create_dir(&file).unwrap();
        assert!(is_due(&file, at(1)));
        assert_eq!(pending(&file, "0.12.0"), None);
    }

    #[test]
    fn broken_cache_is_due_and_not_pending() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("update-check");
        std::fs::write(&file, "garbage").unwrap();
        assert!(is_due(&file, at(1)));
        assert_eq!(pending(&file, "0.12.0"), None);
    }
}
