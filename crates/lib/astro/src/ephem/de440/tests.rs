use super::*;
use crate::ephem::{Body, analytic_position_eci_m};

/// 小さな合成の表: 4 区間（SSB→EMB, EMB→地球, EMB→月, SSB→太陽）、各 2 区間・係数 3 個（2 個は f64、1 個は f32）。
/// 係数は成分ごとに (c0, c1, c2) で、位置 = c0 + c1·x + c2·(2x² − 1)。
fn synthetic() -> Vec<u8> {
    synthetic_from(-86_400.0)
}

/// [`synthetic`] の開始時刻（TDB 秒）を変えたもの。
fn synthetic_from(init: f64) -> Vec<u8> {
    let segs: [(i32, i32, [[f64; 3]; 3]); 4] = [
        (
            0,
            3,
            [[1.0e8, 10.0, 0.5], [2.0e7, 0.0, 0.0], [0.0, 0.0, 0.0]],
        ),
        (
            3,
            399,
            [[4600.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
        ),
        (
            3,
            301,
            [[-3.8e5, 0.0, 0.0], [0.0, 1.0e3, 0.0], [0.0, 0.0, 0.0]],
        ),
        (0, 10, [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0e3, 0.0, 0.0]]),
    ];
    let (n_intervals, n_coeffs, n_f64, components) = (2u32, 3u32, 2u32, 3u32);
    let interval = 86_400.0_f64;
    let mut b = Vec::new();
    b.extend_from_slice(MAGIC);
    b.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    b.extend_from_slice(&(segs.len() as u32).to_le_bytes());
    for (c, t, _) in &segs {
        b.extend_from_slice(&c.to_le_bytes());
        b.extend_from_slice(&t.to_le_bytes());
        for v in [n_intervals, n_coeffs, n_f64, components] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&init.to_le_bytes());
        b.extend_from_slice(&interval.to_le_bytes());
    }
    for (_, _, coeffs) in &segs {
        for comp in coeffs {
            for _ in 0..n_intervals {
                b.extend_from_slice(&comp[0].to_le_bytes());
                b.extend_from_slice(&comp[1].to_le_bytes());
                b.extend_from_slice(&(comp[2] as f32).to_le_bytes());
            }
        }
    }
    b
}

#[test]
fn parses_and_evaluates_synthetic_table() {
    let t = De440::from_bytes(synthetic()).expect("synthetic table");
    assert_eq!(t.span_s(), (-86_400.0, 86_400.0));
    // 区間 1 の中央（x = 0）: 時刻は TDB なので、TT − TDB 補正の分だけ x が 0 からずれる
    let e = Epoch {
        j2000_s: 43_200.0 - (tt_to_tdb_s(43_200.0) - 43_200.0),
    };
    assert!(t.covers(e));
    let moon = t.geocentric_position_m(body_id::MOON, e).expect("moon");
    // 月 = (EMB→月) − (EMB→地球) = (−3.8e5 − 4600, 1e3·x, 0) km、x ≈ 0
    assert!((moon.x - (-3.8e5 - 4600.0) * 1e3).abs() < 1e-3, "{moon:?}");
    assert!(moon.y.abs() < 1e-3);
    // 太陽 = (SSB→太陽) − (SSB→EMB) − (EMB→地球)。z は c0 = 1000 km、x は −(1e8 + 10x + 0.5(2x²−1)) − 4600
    let sun = t.geocentric_position_m(body_id::SUN, e).expect("sun");
    assert!((sun.z - 1.0e6).abs() < 1e-6);
    assert!(
        (sun.x - (-(1.0e8 - 0.5) - 4600.0) * 1e3).abs() < 1.0,
        "{sun:?}"
    );
    // 期間外
    assert!(!t.covers(Epoch { j2000_s: 1e6 }));
    assert!(
        t.geocentric_position_m(body_id::SUN, Epoch { j2000_s: 1e6 })
            .is_none()
    );
    assert!(
        t.geocentric_position_m(body_id::MARS_BARYCENTER, e)
            .is_none()
    );
}

#[test]
fn rejects_malformed_bytes() {
    assert!(De440::from_bytes(b"NOTDE440xxxxxxxx".to_vec()).is_err());
    let mut short = synthetic();
    short.pop();
    assert!(De440::from_bytes(short).is_err());
    let mut bad_version = synthetic();
    bad_version[8] = 9;
    assert!(De440::from_bytes(bad_version).is_err());
    assert!(De440::from_bytes(Vec::new()).is_err());
}

/// 実データ（環境変数 SAT_ASTRO_DE440 のパス）を読み、解析式と比べる。
/// `SAT_ASTRO_DE440=/path/de440.bin cargo test -p sat-astro -- --ignored de440` で実行する。
#[test]
#[ignore = "needs the real de440.bin (20.7 MB)"]
fn real_table_agrees_with_analytic_series() {
    let Ok(path) = std::env::var("SAT_ASTRO_DE440") else {
        return;
    };
    let bytes = std::fs::read(path).expect("cannot read de440.bin");
    let t = De440::from_bytes(bytes).expect("real data");
    let e = Epoch::parse("2027-04-01T00:00:00Z").expect("epoch");
    assert!(t.covers(e));
    for (body, id, max_deg, max_rel) in [
        (Body::Sun, body_id::SUN, 0.001, 1e-4),
        (Body::Moon, body_id::MOON, 0.01, 1e-3),
        (Body::Jupiter, body_id::JUPITER_BARYCENTER, 0.5, 0.01),
    ] {
        let de = t.geocentric_position_m(id, e).expect("within range");
        let an = analytic_position_eci_m(body, e);
        let ang = de.angle_to(an).to_degrees();
        let rel = (de.norm() / an.norm() - 1.0).abs();
        assert!(ang < max_deg && rel < max_rel, "{body:?}: {ang}° / {rel}");
    }
    let (start, end) = t.span_s();
    assert!(start < -4.7e9 && end > 4.7e9, "{start} {end}");
}

fn header(count: u32) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(MAGIC);
    b.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    b.extend_from_slice(&count.to_le_bytes());
    b
}

/// 区間が 1 つも無い表は、どの時刻も覆う（期間が無限）ことにならないように拒否する。
#[test]
fn a_table_without_segments_is_rejected() {
    assert!(De440::from_bytes(header(0)).is_err());
}

/// 記述子の数がファイルの長さに収まらないときは、記述子の領域を検証してから確保する（巨大な数でも落ちずにエラー）。
#[test]
fn a_huge_descriptor_count_is_an_error_without_allocating() {
    assert!(De440::from_bytes(header(u32::MAX)).is_err());
}

/// 係数領域の長さが `usize` を超える記述子は、桁あふれで panic せずエラー。
#[test]
fn an_overflowing_coefficient_area_is_an_error() {
    let mut b = header(1);
    b.extend_from_slice(&0_i32.to_le_bytes());
    b.extend_from_slice(&3_i32.to_le_bytes());
    for v in [u32::MAX, u32::MAX, 0, u32::MAX] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&0.0_f64.to_le_bytes());
    b.extend_from_slice(&1.0_f64.to_le_bytes());
    assert!(De440::from_bytes(b).is_err());
}

/// 太陽と月だけの部分表は、惑星には DE440 の出所を付けず、2050 年を超える日付を「暦が覆う」と言わない。
/// 登録（プロセス全体の `OnceLock`）には触れず、表を直接渡した [`Ephemeris`] で確かめる。
#[test]
fn a_partial_table_does_not_claim_planets_or_dates_beyond_the_analytic_span() {
    use crate::ephem::{Ephemeris, EphemerisSource, covers_with};
    // 2095 年ごろ（J2000 + 3.0e9 s）から 2 日
    let t = De440::from_bytes(synthetic_from(3.0e9)).expect("synthetic table");
    let eph = Ephemeris::with_table(&t);
    let e = Epoch {
        j2000_s: 3.0e9 + 86_400.0,
    };
    assert_eq!(eph.source_for(Body::Sun, e), EphemerisSource::De440);
    assert_eq!(eph.source_for(Body::Moon, e), EphemerisSource::De440);
    assert_eq!(eph.source_for(Body::Mars, e), EphemerisSource::Analytic);
    // 惑星の区間が無いので、2050 年を超える日付は暦の外
    assert!(!covers_with(&eph, e));
    // 解析式の範囲内なら、表が無くても暦の内
    assert!(covers_with(&Ephemeris::analytic(), Epoch { j2000_s: 0.0 }));
}

/// 出所は計算が実際に読む天体で決める。太陽と月だけの部分表では、太陽・月だけなら DE440、惑星を 1 つでも含めば解析式
/// （惑星が解析式なのに DE440 と報告しない）。天体が無ければ解析式。
#[test]
fn the_source_follows_the_bodies_a_calculation_reads() {
    use crate::ephem::{Ephemeris, EphemerisSource};
    let t = De440::from_bytes(synthetic_from(3.0e9)).expect("synthetic table");
    let eph = Ephemeris::with_table(&t);
    let e = Epoch {
        j2000_s: 3.0e9 + 86_400.0,
    };
    assert_eq!(
        eph.source_for_bodies(e, &[Body::Sun, Body::Moon]),
        EphemerisSource::De440
    );
    assert_eq!(
        eph.source_for_bodies(e, &[Body::Sun, Body::Mars]),
        EphemerisSource::Analytic
    );
    assert_eq!(eph.source_for_bodies(e, &[]), EphemerisSource::Analytic);
}

/// 表を渡した暦の位置は表そのもの、解析式の暦は解析式そのもの。相対位置は同じ暦から 2 つの位置を引く。
#[test]
fn an_ephemeris_value_uses_only_the_table_it_was_given() {
    use crate::ephem::{CentralBody, Ephemeris};
    let t = De440::from_bytes(synthetic()).expect("synthetic table");
    let e = Epoch { j2000_s: 0.0 };
    let with = Ephemeris::with_table(&t);
    assert_eq!(
        with.position_eci_m(Body::Sun, e),
        t.geocentric_position_m(body_id::SUN, e).expect("sun")
    );
    assert_eq!(
        Ephemeris::analytic().position_eci_m(Body::Sun, e),
        analytic_position_eci_m(Body::Sun, e)
    );
    // 月から見た太陽 = DE440 の太陽 − DE440 の月（解析式の月を混ぜない）
    let rel = with.relative_position_m(CentralBody::Moon, Body::Sun, e);
    let expect = t.geocentric_position_m(body_id::SUN, e).expect("sun")
        - t.geocentric_position_m(body_id::MOON, e).expect("moon");
    assert_eq!(rel, expect);
}

/// 出所は読む（天体, 日時）の組で決める。表が覆う日の太陽・月だけなら DE440、覆わない日の組が 1 つでも混じれば解析式。
#[test]
fn the_source_follows_the_body_and_day_pairs_a_calculation_reads() {
    use crate::ephem::{Ephemeris, EphemerisSource};
    let t = De440::from_bytes(synthetic_from(3.0e9)).expect("synthetic table");
    let eph = Ephemeris::with_table(&t);
    let inside = Epoch {
        j2000_s: 3.0e9 + 86_400.0,
    };
    let outside = Epoch { j2000_s: 3.1e9 };
    assert_eq!(
        eph.source_for_reads(&[(Body::Sun, inside), (Body::Moon, inside)]),
        EphemerisSource::De440
    );
    assert_eq!(
        eph.source_for_reads(&[(Body::Sun, inside), (Body::Moon, outside)]),
        EphemerisSource::Analytic
    );
    assert_eq!(eph.source_for_reads(&[]), EphemerisSource::Analytic);
}
