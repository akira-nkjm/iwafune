use super::*;

const SAMPLE: &str = "CCSDS_OEM_VERS = 2.0
COMMENT fictional data
CREATION_DATE = 2029-12-01T00:00:00
ORIGINATOR = EXAMPLE

META_START
OBJECT_NAME = PROBE
OBJECT_ID = 2030-000A
CENTER_NAME = EARTH
REF_FRAME = EME2000
TIME_SYSTEM = UTC
START_TIME = 2030-01-01T00:00:00
STOP_TIME = 2030-01-01T00:02:00
META_STOP
COMMENT states
2030-01-01T00:00:00.000 7000.0 0.0 0.0 0.0 7.5 0.0
2030-01-01T00:01:00.000 6985.0 449.7 0.0 -0.48 7.48 0.0 0.0 0.0 0.0
2030-001T00:02:00.500 6939.0 897.0 0.0 -0.96 7.43 0.0
COVARIANCE_START
EPOCH = 2030-01-01T00:00:00
1.0
COVARIANCE_STOP
";

fn states(text: &str) -> Result<Vec<OemState>, OemError> {
    Oem::parse(text)?.segments[0].states()
}

fn message(text: &str) -> String {
    states(text).unwrap_err().to_string()
}

fn epoch(text: &str) -> Epoch {
    Epoch::parse(text).unwrap()
}

/// 状態の行だけを読む（コメント・加速度・共分散は読まない）。通日の時刻も読む。
#[test]
fn the_states_and_headings_are_read() {
    let oem = Oem::parse(SAMPLE).unwrap();
    assert_eq!(oem.originator(), Some("EXAMPLE"));
    assert_eq!(oem.creation_date(), Some("2029-12-01T00:00:00"));
    let segment = &oem.segments[0];
    assert_eq!(segment.object_name(), Some("PROBE"));
    assert_eq!(segment.center_name(), Ok("EARTH"));
    let s = segment.states().unwrap();
    assert_eq!(s.len(), 3);
    assert_eq!(s[1].position_km, [6985.0, 449.7, 0.0]);
    assert_eq!(s[1].velocity_km_s, [-0.48, 7.48, 0.0]);
    assert_eq!(s[2].time, epoch("2030-01-01T00:02:00.5Z"));
}

/// 秒の小数はミリ秒に丸めない（暦日でも通日でも）。1 ms より近い行も別の時刻として読む。
#[test]
fn fractions_finer_than_a_millisecond_are_kept() {
    let text = SAMPLE
        .replace("2030-01-01T00:01:00.000", "2030-01-01T00:01:00.123100")
        .replace("2030-001T00:02:00.500", "2030-001T00:01:00.123200Z");
    let s = states(&text).unwrap();
    assert_eq!(s.len(), 3);
    for (state, expected_s) in s[1..].iter().zip([60.1231, 60.1232]) {
        let error = state.time.seconds_since(s[0].time) - expected_s;
        assert!(error.abs() < 1e-6, "{error}");
    }
    for bad in ["00:01.5", "00:01:00.", "00:01:00.1x"] {
        let text = SAMPLE.replace("00:01:00.000", bad);
        assert!(message(&text).contains("Cannot read the time"), "{bad}");
    }
}

/// 時刻系の換算: 2017 年からは TAI − UTC = 37 s、TT − TAI = 32.184 s、TAI − GPS = 19 s（どれも定義値か公表値）。
#[test]
fn time_systems_are_converted_to_utc() {
    for (system, ahead_s) in [
        ("TAI", 37.0),
        ("TT", 69.184),
        ("TDB", 69.184),
        ("GPS", 18.0),
    ] {
        let text = SAMPLE.replace("= UTC", &format!("= {system}"));
        let first = states(&text).unwrap()[0].time;
        let error = epoch("2030-01-01T00:00:00Z").seconds_since(first) - ahead_s;
        assert!(error.abs() < 1e-6, "{system}: {error}");
    }
    let old = SAMPLE.replace("= UTC", "= TDB").replace("2030-", "2015-");
    assert!(message(&old).contains("only from 2017-01-01"));
    assert!(message(&SAMPLE.replace("= UTC", "= MET")).contains("time system MET"));
}

/// 使ってよい範囲（`USEABLE_…`）の外の行は渡さない。
#[test]
fn rows_outside_the_useable_span_are_dropped() {
    let text = SAMPLE.replace(
        "META_STOP",
        "USEABLE_START_TIME = 2030-01-01T00:01:00\nMETA_STOP",
    );
    let s = states(&text).unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].time, epoch("2030-01-01T00:01:00Z"));
}

/// 表せない座標系は選んだ区間だけで断る。ほかの区間は使える。
#[test]
fn another_frame_is_refused_for_that_segment_only() {
    assert_eq!(
        message(&SAMPLE.replace("EME2000", "TOD")),
        "line 6: The frame TOD cannot be imported (only EME2000, J2000, ICRF, GCRF); export the file in one of them"
    );
    let body = &SAMPLE[SAMPLE.find("META_START").unwrap()..];
    let two = format!("{SAMPLE}{}", body.replace("EME2000", "TOD"));
    let oem = Oem::parse(&two).unwrap();
    assert_eq!(oem.segments.len(), 2);
    assert!(oem.segments[0].states().is_ok() && oem.segments[1].states().is_err());
    assert!(states(&SAMPLE.replace("EME2000", "ICRF")).is_ok());
}

/// 読めないものは行を示して断る。
#[test]
fn unreadable_files_name_the_line() {
    for (text, expected) in [
        ("<oem/>".to_owned(), "line 1: This is an XML file"),
        ("time,x\n".to_owned(), "line 1: Not a CCSDS OEM file"),
        (
            SAMPLE.replace("6985.0", "abc"),
            "line 17: `abc` is not a number",
        ),
        (
            SAMPLE.replace(" 7.5 0.0", " 7.5"),
            "line 16: Expected a time",
        ),
        (
            SAMPLE.replace("T00:01:00.000", "T00:00:00"),
            "line 17: The time is not after",
        ),
        (
            SAMPLE.replace("2030-001T", "2030-366T"),
            "line 18: Cannot read the time",
        ),
        (
            SAMPLE.replace("REF_FRAME = EME2000\n", ""),
            "line 6: The metadata has no REF_FRAME",
        ),
        (
            "CCSDS_OEM_VERS = 2.0\n".to_owned(),
            "The file ends before the first state",
        ),
    ] {
        let found = message(&text);
        assert!(found.starts_with(expected), "{found}");
    }
}
