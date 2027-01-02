use super::*;

fn sh(script: &str, dir: &std::path::Path) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", script]).current_dir(dir);
    command
}

/// 孫が `survived` を書く前に、呼び出しが返り、孫も止まっていること。
fn assert_grandchild_stops(after: &str, limit: Duration, cancel: bool) -> Finished {
    let dir = tempfile::tempdir().unwrap();
    let script = format!("(sleep 1; touch survived) & echo started; {after}");
    let start = Instant::now();
    let finished = run(sh(&script, dir.path()), limit, &AtomicBool::new(cancel)).unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
    thread::sleep(Duration::from_millis(1200).saturating_sub(start.elapsed()));
    assert!(!dir.path().join("survived").exists());
    finished
}

#[test]
fn a_timeout_stops_the_children_of_the_program_too() {
    let finished = assert_grandchild_stops("wait", Duration::from_millis(200), false);
    assert!(matches!(finished.end, End::TimedOut), "{finished:?}");
    assert_eq!(finished.log, "started\n");
}

#[test]
fn what_a_finished_program_left_running_is_stopped() {
    let finished = assert_grandchild_stops("exit 3", Duration::from_secs(20), false);
    let End::Exited(status) = finished.end else {
        panic!("{finished:?}")
    };
    assert_eq!(status.code(), Some(3));
}

#[test]
fn a_cancelled_run_stops() {
    let finished = assert_grandchild_stops("wait", Duration::from_secs(20), true);
    assert!(matches!(finished.end, End::Cancelled), "{finished:?}");
}

/// 記録は末尾だけを残し、途中で切れた行から始めない。
#[test]
fn the_log_keeps_whole_lines_at_the_end() {
    let script = "i=0; while [ $i -lt 9000 ]; do echo line $i; i=$((i+1)); done; echo last >&2";
    let dir = tempfile::tempdir().unwrap();
    let command = sh(script, dir.path());
    let limit = Duration::from_secs(20);
    let log = run(command, limit, &AtomicBool::new(false)).unwrap().log;
    assert!(log.len() <= LOG_LIMIT && log.len() > LOG_LIMIT / 2);
    assert!(log.starts_with("line ") && log.contains("last\n"), "{log}");
}
