//! 原典 C に付属する 17 ケースの検証出力（`data/nrlmsise00_reference.txt`）との突き合わせ。

use super::*;

const REFERENCE: &str = include_str!("../../../data/nrlmsise00_reference.txt");
const RELATIVE_TOLERANCE: f64 = 1e-14;

struct Record {
    input: Nrlmsise00Input,
    expected: [f64; 11],
}

fn records() -> Vec<Record> {
    REFERENCE
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|line| {
            let f: Vec<f64> = line
                .split_whitespace()
                .map(|t| t.parse::<f64>().expect("number"))
                .collect();
            assert_eq!(f.len(), 21, "column count: {line}");
            let geomagnetic = if f[9] == 1.0 {
                GeomagneticActivity::ThreeHourlyAp([100.0; 7])
            } else {
                GeomagneticActivity::DailyAp(f[8])
            };
            let mut expected = [0.0; 11];
            expected.copy_from_slice(&f[10..21]);
            Record {
                input: Nrlmsise00Input {
                    day_of_year: f[0] as u16,
                    seconds_of_day_ut: f[1],
                    altitude_m: f[2] * 1000.0,
                    latitude_deg: f[3],
                    longitude_deg: f[4],
                    local_solar_time_h: f[5],
                    weather: SpaceWeather {
                        f107_81day_avg: f[6],
                        f107_daily: f[7],
                        geomagnetic,
                    },
                },
                expected,
            }
        })
        .collect()
}

#[test]
fn reproduces_the_reference_output_of_the_original_implementation() {
    let records = records();
    assert_eq!(records.len(), 17);
    let mut compared = 0;
    for (case, r) in records.iter().enumerate() {
        let (d, t_inf, t_alt) = evaluate_cgs_for_tests(&r.input);
        let actual = [
            d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7], d[8], t_inf, t_alt,
        ];
        for (i, (&got, &want)) in actual.iter().zip(r.expected.iter()).enumerate() {
            assert!(got.is_finite(), "case {case} quantity {i}: {got}");
            if want == 0.0 {
                assert_eq!(got, 0.0, "case {case} quantity {i}");
                continue;
            }
            compared += 1;
            let rel = (got - want).abs() / want.abs();
            assert!(
                rel <= RELATIVE_TOLERANCE,
                "case {case} quantity {i}: {got:e} vs {want:e} ({rel:e})"
            );
        }
    }
    assert!(compared >= 150, "{compared}");
}

#[test]
fn si_output_converts_units() {
    let r = &records()[0];
    let out = evaluate(&r.input);
    // 400 km, 原典: 4.0747e-15 g/cm³ = 4.0747e-12 kg/m³
    assert!((out.total_mass_density_kg_m3 / (r.expected[5] * 1e3) - 1.0).abs() < 1e-14);
    assert!((out.o_m3 / (r.expected[1] * 1e6) - 1.0).abs() < 1e-14);
    assert!((out.exospheric_temperature_k - r.expected[9]).abs() < 1e-9);
}

#[test]
fn below_ground_is_clamped_and_finite() {
    let input = Nrlmsise00Input::from_geodetic(
        172,
        29_000.0,
        -5_000.0,
        60.0,
        -70.0,
        SpaceWeather::nominal(),
    );
    assert_eq!(input.altitude_m, 0.0);
    assert!(evaluate(&input).total_mass_density_kg_m3.is_finite());
}

/// 地方太陽時は 0〜24 h に折り返す（UT の秒が大きく経度が東でも 24 h を超えない）。
#[test]
fn local_solar_time_is_wrapped_into_a_day() {
    let w = SpaceWeather::nominal();
    for (sec, lon) in [
        (80_000.0, 170.0),
        (3_600.0, -170.0),
        (0.0, -15.0),
        (86_399.0, 180.0),
        // 極小の負の値は、24 を足した丸めで 24.0 になる（[0, 24) の外）
        (0.0, -1e-14),
    ] {
        let i = Nrlmsise00Input::from_geodetic(100, sec, 400e3, 10.0, lon, w);
        assert!(
            (0.0..24.0).contains(&i.local_solar_time_h),
            "{sec} {lon}: {}",
            i.local_solar_time_h
        );
    }
}

const AP_HISTORY_REFERENCE: &str =
    include_str!("../../../data/nrlmsise00_ap_history_reference.txt");

/// 7 つの ap が互いに違う 3 時間ごとの履歴（switches[9] = -1）での、原典 C の出力との突き合わせ。
/// 参照値は公開の C の実装（commit bc9a2feb）を変えずに実行したもの（手順はファイルの見出し）。
#[test]
fn reproduces_the_original_implementation_with_a_varied_ap_history() {
    let mut cases = 0;
    for line in AP_HISTORY_REFERENCE.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<f64> = line
            .split_whitespace()
            .map(|t| t.parse().expect("number"))
            .collect();
        assert_eq!(f.len(), 26, "column count: {line}");
        let mut ap = [0.0; 7];
        ap.copy_from_slice(&f[8..15]);
        let input = Nrlmsise00Input {
            day_of_year: f[0] as u16,
            seconds_of_day_ut: f[1],
            altitude_m: f[2] * 1000.0,
            latitude_deg: f[3],
            longitude_deg: f[4],
            local_solar_time_h: f[5],
            weather: SpaceWeather {
                f107_81day_avg: f[6],
                f107_daily: f[7],
                geomagnetic: GeomagneticActivity::ThreeHourlyAp(ap),
            },
        };
        let (d, t_inf, t_alt) = evaluate_cgs_for_tests(&input);
        let got = [
            d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7], d[8], t_inf, t_alt,
        ];
        for (i, (&g, &w)) in got.iter().zip(&f[15..26]).enumerate() {
            if w == 0.0 {
                assert_eq!(g, 0.0, "line {cases} quantity {i}");
            } else {
                let rel = (g - w).abs() / w.abs();
                assert!(
                    rel <= RELATIVE_TOLERANCE,
                    "line {cases} quantity {i}: {g:e} vs {w:e} ({rel:e})"
                );
            }
        }
        cases += 1;
    }
    assert!(cases >= 6, "{cases}");
}
