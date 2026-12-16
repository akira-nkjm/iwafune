//! 履歴ファイルの追記・再生・圧縮・壊れ方のテスト。

use super::*;
use std::path::PathBuf;

fn entry(n: usize, body: &str) -> Entry {
    Entry {
        cli: vec![format!("fune set {n}")],
        at: 0,
        before: Revision(format!("r{n}")),
        after: Revision(format!("r{}", n + 1)),
        changes: vec![FileChange {
            path: "a.toml".into(),
            before: Some(body.into()),
            after: None,
        }],
    }
}

fn file(dir: &Path) -> PathBuf {
    dir.join(HISTORY_FILE)
}

fn bytes(dir: &Path) -> Vec<u8> {
    fs::read(file(dir)).unwrap()
}

fn lines(dir: &Path) -> usize {
    bytes(dir).iter().filter(|&&b| b == b'\n').count()
}

/// 再生した状態がメモリの状態と同じか。
fn same(a: &Journal, b: &Journal) {
    assert_eq!(a.entries, b.entries);
    assert_eq!(a.head, b.head);
}

fn append(j: &mut Journal, dir: &Path, n: usize) {
    j.append_entry(dir, entry(n, "x")).unwrap();
}

#[test]
fn round_trips_and_appending_equals_reloading() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::load(dir.path());
    assert!(j.entries().is_empty());
    for n in 0..3 {
        append(&mut j, dir.path(), n);
        same(&j, &Journal::load(dir.path()));
    }
    assert_eq!(j.head(), 3);
    assert_eq!(lines(dir.path()), 4); // header + 3 entries
}

#[test]
fn record_lines_are_tagged_and_compact() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    append(&mut j, dir.path(), 0);
    j.move_head(dir.path(), 0).unwrap();
    let text = String::from_utf8(bytes(dir.path())).unwrap();
    let rows: Vec<&str> = text.lines().collect();
    assert_eq!(rows[0], r#"{"type":"header","version":1}"#);
    assert!(rows[1].starts_with(
        r#"{"type":"entry","cli":["fune set 0"],"at":0,"before":"r0","after":"r1","changes":["#
    ));
    assert_eq!(rows[2], r#"{"type":"head","head":0}"#);
}

#[test]
fn undo_and_redo_positions_are_replayed() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    for n in 0..3 {
        append(&mut j, dir.path(), n);
    }
    j.move_head(dir.path(), 1).unwrap();
    let back = Journal::load(dir.path());
    assert_eq!(back.head(), 1);
    assert_eq!(back.entries().len(), 3);
    assert_eq!(back.undoable().map(|e| e.before.0.as_str()), Some("r0"));
    assert_eq!(back.redoable().map(|e| e.before.0.as_str()), Some("r1"));
    j.move_head(dir.path(), 2).unwrap();
    same(&j, &Journal::load(dir.path()));
    assert!(j.move_head(dir.path(), 4).is_err());
}

#[test]
fn new_edit_after_undo_drops_the_redo_side_on_reload() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    append(&mut j, dir.path(), 0);
    append(&mut j, dir.path(), 1);
    j.move_head(dir.path(), 1).unwrap();
    append(&mut j, dir.path(), 5);
    assert_eq!(j.entries().len(), 2);
    let back = Journal::load(dir.path());
    same(&j, &back);
    assert!(back.redoable().is_none());
    assert_eq!(back.undoable().map(|e| e.before.0.as_str()), Some("r5"));
}

#[test]
fn entry_count_limit_applies_on_reload() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    for n in 0..MAX_ENTRIES + 10 {
        append(&mut j, dir.path(), n);
    }
    assert_eq!(j.entries().len(), MAX_ENTRIES);
    let back = Journal::load(dir.path());
    same(&j, &back);
    assert_eq!(back.entries()[0].before.0, "r10");
}

#[test]
fn byte_limit_applies_on_reload_and_keeps_the_newest() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    let big = "x".repeat(MAX_BYTES / 2 + 1);
    j.append_entry(dir.path(), entry(0, &big)).unwrap();
    j.append_entry(dir.path(), entry(1, &big)).unwrap();
    assert_eq!(j.entries().len(), 1);
    let back = Journal::load(dir.path());
    same(&j, &back);
    assert_eq!(back.entries()[0].before.0, "r1");
}

#[test]
fn n_edits_append_n_lines_without_rewriting_earlier_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    append(&mut j, dir.path(), 0);
    let mut before = bytes(dir.path());
    for n in 1..6 {
        append(&mut j, dir.path(), n);
        let now = bytes(dir.path());
        assert!(now.starts_with(&before), "earlier bytes were rewritten");
        assert_eq!(lines(dir.path()), n + 2);
        before = now;
    }
    j.move_head(dir.path(), 3).unwrap();
    assert!(bytes(dir.path()).starts_with(&before));
}

#[test]
fn compaction_waits_for_dead_weight_and_preserves_state() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    // 編集を足してから、やり直しの側を新しい編集で捨てる（捨てた行が死んだ重みになる）
    for n in 0..4 {
        append(&mut j, dir.path(), n);
    }
    j.move_head(dir.path(), 0).unwrap();
    // 4 編集 + head 行が生きている。新しい編集で 4 編集が死ぬ
    let len_before = bytes(dir.path()).len();
    append(&mut j, dir.path(), 9);
    // 死んだ重み（4 編集 + head）は生きている重み（header + 1 編集）より大きいので書き直された
    assert!(bytes(dir.path()).len() < len_before);
    assert_eq!(lines(dir.path()), 2);
    same(&j, &Journal::load(dir.path()));
    // 位置が手前にあるときは、最新の head 行だけが残る
    append(&mut j, dir.path(), 10);
    j.move_head(dir.path(), 1).unwrap();
    let back = Journal::load(dir.path());
    same(&j, &back);
    assert_eq!(back.head(), 1);
    assert_eq!(back.entries().len(), 2);
}

#[test]
fn compaction_rewrites_when_dead_exceeds_live_and_not_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    append(&mut j, dir.path(), 0);
    append(&mut j, dir.path(), 1);
    // 位置行は小さいので、しばらくは書き直さず足すだけ
    let mut flips = 0;
    let mut len = bytes(dir.path()).len();
    loop {
        j.move_head(dir.path(), 1).unwrap();
        j.move_head(dir.path(), 2).unwrap();
        flips += 1;
        let now = bytes(dir.path()).len();
        if now < len {
            break;
        }
        len = now;
        assert!(flips < 100, "never compacted");
    }
    assert!(flips > 1, "compacted too eagerly");
    let after = Journal::load(dir.path());
    same(&j, &after);
    assert_eq!(lines(dir.path()), 3);
}

#[test]
fn file_stays_bounded_under_edit_undo_redo() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    let body = "y".repeat(2000);
    let mut max = 0;
    for n in 0..(MAX_ENTRIES * 5) {
        j.append_entry(dir.path(), entry(n, &body)).unwrap();
        if n % 3 == 0 {
            j.move_head(dir.path(), j.head() - 1).unwrap();
            j.move_head(dir.path(), j.head() + 1).unwrap();
        }
        max = max.max(bytes(dir.path()).len());
        same(&j, &Journal::load(dir.path()));
    }
    // 生きている分は 100 編集 * 約 2 KB。ファイルはその 2 倍と少しを超えない
    assert!(max < 2 * MAX_ENTRIES * 2300 + 4096, "grew to {max}");
}

#[test]
fn truncated_last_line_is_ignored_and_not_glued() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    append(&mut j, dir.path(), 0);
    append(&mut j, dir.path(), 1);
    let good = bytes(dir.path());
    let mut torn = good.clone();
    torn.extend_from_slice(br#"{"type":"entry","cli":["fu"#);
    fs::write(file(dir.path()), &torn).unwrap();
    let mut back = Journal::load(dir.path());
    assert_eq!(back.entries().len(), 2);
    append(&mut back, dir.path(), 2);
    let now = bytes(dir.path());
    assert!(now.starts_with(&good), "the partial tail was not cut");
    let again = Journal::load(dir.path());
    assert_eq!(again.entries().len(), 3);
    same(&back, &again);
}

#[test]
fn unparsable_last_line_with_newline_is_ignored_too() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = Journal::default();
    append(&mut j, dir.path(), 0);
    let mut text = bytes(dir.path());
    text.extend_from_slice(b"garbage\n");
    fs::write(file(dir.path()), &text).unwrap();
    let mut back = Journal::load(dir.path());
    assert_eq!(back.entries().len(), 1);
    back.move_head(dir.path(), 0).unwrap();
    assert_eq!(Journal::load(dir.path()).head(), 0);
    assert_eq!(lines(dir.path()), 3);
}

#[test]
fn unusable_files_read_as_empty_and_are_replaced_on_write() {
    let cases: [(&str, String); 5] = [
        ("garbage in the middle", {
            let dir = tempfile::tempdir().unwrap();
            let mut j = Journal::default();
            append(&mut j, dir.path(), 0);
            let text = String::from_utf8(bytes(dir.path())).unwrap();
            let (h, rest) = text.split_once('\n').unwrap();
            format!("{h}\nnot json\n{rest}")
        }),
        (
            "wrong version",
            "{\"type\":\"header\",\"version\":99}\n".into(),
        ),
        ("no header", "{\"type\":\"head\",\"head\":0}\n".into()),
        (
            "head beyond the entries",
            "{\"type\":\"header\",\"version\":1}\n{\"type\":\"head\",\"head\":3}\n".into(),
        ),
        ("not json at all", "not json".into()),
    ];
    for (name, text) in cases {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(WORK_DIR)).unwrap();
        fs::write(file(dir.path()), &text).unwrap();
        let mut j = Journal::load(dir.path());
        assert!(j.entries().is_empty(), "{name}");
        assert_eq!(j.head(), 0, "{name}");
        append(&mut j, dir.path(), 7);
        let back = Journal::load(dir.path());
        assert_eq!(back.entries().len(), 1, "{name}");
        assert_eq!(lines(dir.path()), 2, "{name}");
    }
}

#[test]
fn old_history_json_is_not_read_and_is_removed_on_first_write() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(WORK_DIR)).unwrap();
    let legacy = dir.path().join(LEGACY_HISTORY_FILE);
    fs::write(&legacy, r#"{"version":1,"entries":[],"head":0}"#).unwrap();
    let mut j = Journal::load(dir.path());
    assert!(j.entries().is_empty());
    assert!(legacy.exists());
    append(&mut j, dir.path(), 0);
    assert!(!legacy.exists());
    assert!(file(dir.path()).exists());
}
