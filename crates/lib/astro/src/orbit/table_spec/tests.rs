use super::*;
use crate::orbit::{Cycle, OrbitSpec, Trajectory};
use crate::shadow::ShadowModel;
use crate::timeline::eclipse_intervals;
use sat_units::typed::Qty;

fn epoch() -> Epoch {
    Epoch::parse("2027-04-01T00:00:00Z").expect("epoch")
}

/// 高度 550 km の円軌道（二体）。
fn circular() -> OrbitSpec {
    let mut o = OrbitSpec::circular_about(
        CentralBody::Earth,
        epoch(),
        Qty::from_raw(550e3),
        Qty::from_raw(1.1),
        Qty::from_raw(0.4),
    );
    o.propagator = crate::orbit::Propagator::Kepler;
    o
}

/// 円軌道を 1 周 `per_orbit` 行で `orbits` 周ぶん表にした軌道（表の時刻は `t0_s` から）。
fn sampled(per_orbit: usize, orbits: usize, t0_s: f64) -> (OrbitSpec, TableSpec) {
    let o = circular();
    let step = o.period_s() / per_orbit as f64;
    let t: Vec<f64> = (0..=per_orbit * orbits).map(|i| i as f64 * step).collect();
    let states = o.states_at(&t).unwrap();
    let times = t.iter().map(|t| t + t0_s).collect();
    let table = StateTable::new(times, states).unwrap();
    let zero = epoch().plus_seconds(-t0_s);
    (o, TableSpec::new(zero, CentralBody::Earth, table))
}

/// 行の時刻では行の値そのもの、行の間（中点）では位置の相対誤差が 3 次のエルミート補間の理論値 `(2π/n)⁴/384` に合う。
#[test]
fn interpolation_error_matches_the_hermite_formula() {
    for n in [20_usize, 100] {
        let (o, spec) = sampled(n, 1, 0.0);
        let step = o.period_s() / n as f64;
        let at_rows = spec.states_at(&[0.0, step, 3.0 * step]).unwrap();
        assert_eq!(at_rows[0], spec.table.states()[0]);
        assert_eq!(at_rows[2], spec.table.states()[3]);
        let mid = 2.5 * step;
        let got = spec.states_at(&[mid]).unwrap()[0];
        let want = o.state_at(mid).unwrap();
        let relative = (got.r_eci - want.r_eci).norm() / want.r_eci.norm();
        let theory = (TAU / n as f64).powi(4) / 384.0;
        assert!(
            (relative / theory - 1.0).abs() < 0.05,
            "{n} rows: {relative:e}, theory {theory:e}"
        );
    }
}

/// 元期は最初の行の時刻、期間は最後の行まで。繰り返しは 1 回限りで、要素も高度も持たない。
#[test]
fn a_table_orbit_is_one_off_over_its_rows() {
    let (o, spec) = sampled(50, 2, 1000.0);
    let t = Trajectory::Table(spec);
    assert!(t.epoch().seconds_since(epoch()).abs() < 1e-6);
    let span = 2.0 * o.period_s();
    let Cycle::OneOff { span_s } = t.cycle() else {
        panic!("a table orbit does not repeat");
    };
    assert!((span_s - span).abs() < 1e-6);
    assert_eq!(t.span_s(), Some(span_s));
    assert!(t.elements().is_none() && t.altitude_m().is_none());
    assert!(t.ranges_from_earth());
    assert!((t.table_step_s() - o.period_s() / 100.0).abs() < 1e-3);
}

/// 表の範囲の外は、前も後もエラー（延長しない）。端の丸めの分だけは許す。
#[test]
fn times_outside_the_rows_are_an_error() {
    let (_, spec) = sampled(50, 1, 0.0);
    let end = spec.span_s;
    let t = Trajectory::Table(spec);
    assert!(t.state_at(end).is_ok());
    assert!(t.state_at(end + 1e-6).is_ok());
    for bad in [-1.0, end + 1.0] {
        let e = t.state_at(bad).unwrap_err().to_string();
        assert!(e.contains("outside the orbit table"), "{e}");
        assert!(e.contains("2027-04-01"), "{e}");
    }
    assert!(t.track(end, 30.0).is_ok());
    assert!(t.track(end + 1.0, 30.0).is_err());
    // 期間を延ばしても、表の外は求められない
    let longer = t.with_span(2.0 * end);
    assert!(longer.track(2.0 * end, 30.0).is_err());
}

/// 許容の中で行の外に出た時刻は、端の行の値になる（延長しない）。行の間隔が許容より狭い表でも、補間の道具でも同じ。
#[test]
fn a_time_within_the_tolerance_takes_the_end_row() {
    let row = |x: f64| OrbitState {
        r_eci: Vec3::new(x, 0.0, 0.0),
        v_eci: Vec3::new(0.0, 0.0, 0.0),
    };
    let (first, last) = (row(7_000_000.0), row(7_000_000.001));
    let table = StateTable::new(vec![0.0, 1e-6], vec![first, last]).unwrap();
    let t = Trajectory::Table(TableSpec::new(epoch(), CentralBody::Earth, table));
    let end = 0.000_501;
    assert_eq!(t.state_at(-0.0005).unwrap(), first);
    assert_eq!(t.state_at(end).unwrap(), last);
    let track = t.track(end, 30.0).unwrap();
    assert_eq!(track.state_at(end), last);
}

/// 任意の時刻の道具は、行をそのまま使うので `states_at` と同じ値になる。
#[test]
fn the_track_uses_the_given_rows() {
    let (_, spec) = sampled(40, 1, 500.0);
    let t = Trajectory::Table(spec);
    let track = t.track(3000.0, 1.0).unwrap();
    for s in [0.0, 77.7, 1234.5, 3000.0] {
        let (a, b) = (track.state_at(s), t.state_at(s).unwrap());
        assert!((a.r_eci - b.r_eci).norm() < 1e-3, "{s}");
    }
}

/// 始めの時刻を付け替えると、同じ時刻に同じ状態で、期間は残りの長さ。範囲の外からは始められない。
#[test]
fn starting_later_keeps_the_motion_and_shortens_the_span() {
    let (_, spec) = sampled(60, 1, 250.0);
    let t = Trajectory::Table(spec);
    let span = t.span_s().unwrap();
    let start = t.epoch().plus_seconds(1000.0);
    let later = t.starting_at(start).unwrap();
    assert_eq!(later.epoch(), start);
    assert!((later.span_s().unwrap() - (span - 1000.0)).abs() < 1e-6);
    let (a, b) = (later.state_at(500.0).unwrap(), t.state_at(1500.0).unwrap());
    assert!((a.r_eci - b.r_eci).norm() < 1e-3);
    assert!(t.starting_at(t.epoch().plus_seconds(-10.0)).is_err());
    assert!(t.starting_at(t.epoch().plus_seconds(span)).is_err());
}

/// 蝕の時間は、同じ円軌道を要素で書いたときと合う（表の軌道が日陰の計算にそのまま使える）。
#[test]
fn eclipses_match_the_same_orbit_given_as_elements() {
    let (o, spec) = sampled(100, 2, 0.0);
    let span = spec.span_s;
    let total = |t: &Trajectory| -> f64 {
        eclipse_intervals(t, &t.track(span, 30.0).unwrap(), span, ShadowModel::Conical)
            .unwrap()
            .iter()
            .flat_map(|c| c.outer.iter())
            .map(|i| i.end - i.start)
            .sum()
    };
    let table = total(&Trajectory::Table(spec));
    let elements = total(&Trajectory::Elements(o));
    assert!(elements > 1000.0);
    assert!((table - elements).abs() < 0.1, "{table} {elements}");
}

/// 値の誤りは、行の番号つきのエラーにする。
#[test]
fn bad_rows_are_named() {
    let s = circular().state_at(0.0).unwrap();
    let error = |t: Vec<f64>, s: Vec<OrbitState>| StateTable::new(t, s).unwrap_err().to_string();
    assert!(error(vec![0.0], vec![s]).contains("at least two rows"));
    assert!(error(vec![0.0, 1.0], vec![s]).contains("at least two rows"));
    assert!(error(vec![0.0, 5.0, 5.0], vec![s; 3]).contains("row 3 is not after row 2"));
    assert!(error(vec![0.0, f64::NAN], vec![s; 2]).contains("Row 2"));
    let e = StateTable::new(vec![0.0, 5.0, 5.0], vec![s; 3]).unwrap_err();
    assert_eq!(e.row, Some(2));
    let zero = OrbitState {
        r_eci: Vec3::ZERO,
        ..s
    };
    assert!(error(vec![0.0, 1.0], vec![s, zero]).contains("Row 2"));
}

/// JSON は `source = "table"` で書け、読み戻すと同じ。行の数の食い違いと、表の外まで続く期間は読まない。
#[test]
fn json_round_trips_and_is_checked() {
    let (_, spec) = sampled(10, 1, 100.0);
    let t = Trajectory::Table(spec);
    let v = serde_json::to_value(&t).unwrap();
    assert_eq!(v["source"], "table");
    let back: Trajectory = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(serde_json::to_value(&back).unwrap(), v);
    assert_eq!(back.state_at(123.0).unwrap(), t.state_at(123.0).unwrap());

    let read_error = |v: serde_json::Value| {
        serde_json::from_value::<Trajectory>(v)
            .unwrap_err()
            .to_string()
    };
    let mut short = v.clone();
    short["table"]["times_s"].as_array_mut().unwrap().pop();
    assert!(read_error(short).contains("the numbers must be equal"));
    let mut long = v;
    long["span_s"] = 1.0e9.into();
    assert!(read_error(long).contains("outside the orbit table"));
}

/// 食い違いが無い表でも、返す添字は区間の後の行（最初の区間なら 1）。
#[test]
fn velocity_mismatch_names_the_later_row_even_when_it_is_zero() {
    let row = |x: f64| OrbitState {
        r_eci: Vec3::new(x, 0.0, 0.0),
        v_eci: Vec3::new(1.0, 0.0, 0.0),
    };
    let table = StateTable::new(vec![0.0, 1.0], vec![row(1.0), row(2.0)]).unwrap();
    assert_eq!(table.velocity_mismatch(), (1, 0.0));
}

/// 位置と速度の食い違いは、円軌道では台形則の誤差 `(2π/n)²/12`。速度の単位を 1000 倍誤ると 1 に近い。
#[test]
fn velocity_mismatch_is_small_for_a_real_orbit_and_large_for_a_wrong_unit() {
    let (_, spec) = sampled(50, 1, 0.0);
    let (_, ratio) = spec.table.velocity_mismatch();
    let theory = (TAU / 50.0).powi(2) / 12.0;
    assert!((ratio / theory - 1.0).abs() < 0.01, "{ratio} {theory}");
    let wrong = spec
        .table
        .states()
        .iter()
        .map(|s| OrbitState {
            v_eci: s.v_eci * 1e-3,
            ..*s
        })
        .collect();
    let wrong = StateTable::new(spec.table.times_s().to_vec(), wrong).unwrap();
    assert!(wrong.velocity_mismatch().1 > 0.99);
}
