//! 親と子の日付つきの遷移（`child`）の検証: 手計算・無日付のパッチドコニックとの極限・時間の式の往復・誤りの扱い・
//! 近地点と遠地点での違い。許容は「手計算の値を書いた桁」「丸め」「根の探索の幅」から決める（結果に合わせて決めていない）。

use super::*;
use crate::constants::{MU_EARTH, R_EARTH, R_MOON};
use crate::ephem::CentralBody;
use crate::time::Epoch;
use crate::transfer::patched_conic;

fn epoch(s: &str) -> Epoch {
    Epoch::parse(s).expect("epoch")
}

fn leo() -> Apsides {
    Apsides::circular(R_EARTH + 200e3)
}

fn lunar_orbit() -> Apsides {
    Apsides::circular(R_MOON + 100e3)
}

fn close(got: f64, want: f64, tol: f64, what: &str) {
    assert!(
        (got - want).abs() <= tol,
        "{what}: {got} differs from {want} by more than {tol}"
    );
}

/// 手計算の月の状態（地心 ECI。数字は文字どおりで、暦から取らない）: 面と赤緯を持つ一般の向き。
fn literal_moon() -> OrbitState {
    OrbitState {
        r_eci: Vec3::new(-2.9e8, 2.1e8, 1.2e8),
        v_eci: Vec3::new(-500.0, -800.0, 450.0),
    }
}

/// 手計算の例（地球 → 月）。駐車軌道は高度 200 km の円（q = 6 578 137 m）、月は [`literal_moon`]（R = |r| = 377 624.152 km、
/// 赤緯 18.5285°）、離心率を e = 0.97 と決めて飛行時間をその楕円から出し、その時間を渡して解が e = 0.97 に戻ることと、
/// 噴射・超過速度が手の式と合うことを見る。
///
/// 1. a = q / (1 − e) = 219 271.233 km、n = √(μ/a³)。cos E = (1 − R/a)/e = −0.99554948 → E。
/// 2. 飛行時間 T = (E − e sin E)/n = 286 722.438155 s（3.3185 日。Kepler の式）。
/// 3. 近点の速さ v_p = √(μ(1 + e)/q) = 10 925.732013 m/s、駐車軌道の円の速さ √(μ/q) = 7 784.261749 m/s、
///    出発の噴射 = 3 141.470264 m/s。C3 = v_p² − 2μ/q = −1 817 841.929 m²/s²。
/// 4. cos θ = (cos E − e)/(1 − e cos E) = −0.99554948（θ = 174.5924°）、p = a(1 − e²) = 12 958.930 km。
///    月の位置での速度は √(μ/p) = 5 546.3... m/s を使い、動径成分 √(μ/p) e sin θ = 506.982197 m/s（外向き）、
///    接線成分 √(μ/p)(1 + e cos θ) = 190.324061 m/s（月の面の中で順行）。速さ 541.529497 m/s。
/// 5. 月の面の基底 r̂ = r/R、n̂ = r × v / |r × v|、t̂ = n̂ × r̂ で v_到着 = 506.98 r̂ + 190.32 t̂ → v∞ = v_到着 − v_月、|v∞| = 951.777732 m/s。
/// 6. 月の高度 100 km（r = 1 837 400 m、μ_月 = 4.9028e12）での捕獲の噴射:
///    √(v∞² + 2μ_月/r) − √(μ_月/r) = 865.005888 m/s。
///
/// 値は上の式を、このモジュールの解法とは別の古典の式（E・近点の時間）で評価して小数 6 桁まで書いた。許容 1e-5 は、その桁の丸め（5e-7）と、
/// 日付の `Epoch` の丸め（T の相対 4e-13 が e を介して動かす量）の余裕。
#[test]
fn hand_calculation_to_child() {
    let t = 286_722.438_155_137_06;
    let depart = epoch("2030-01-01T00:00:00Z");
    let d = assemble(
        (CentralBody::Earth, CentralBody::Moon),
        Direction::ToChild,
        (leo(), Some(lunar_orbit())),
        literal_moon(),
        (depart, depart.plus_seconds(t)),
    )
    .expect("transfer");
    close(d.departure.delta_v_m_s, 3_141.470_264, 1e-5, "TLI");
    close(d.c3_m2_s2, -1_817_841.929_1, 1e-4, "C3");
    close(d.v_inf_arrival_m_s.norm(), 951.777_732, 1e-5, "v-inf");
    let loi = d.arrival.expect("capture");
    close(loi.delta_v_m_s, 865.005_888, 1e-5, "LOI");
    close(
        d.departure_declination_rad.to_degrees(),
        18.528_497_2,
        1e-7,
        "declination",
    );
    // 近点の位置は駐車軌道の半径で、速度に直交し、面は月の軌道面（法線 r × v）
    close(d.cruise_state.r_eci.norm(), R_EARTH + 200e3, 1e-6, "radius");
    close(
        d.cruise_state.r_eci.dot(d.cruise_state.v_eci),
        0.0,
        1e-3,
        "r.v",
    );
    let n = literal_moon()
        .r_eci
        .cross(literal_moon().v_eci)
        .normalized()
        .expect("n");
    close(d.cruise_state.r_eci.dot(n), 0.0, 1e-6, "plane");
    assert!(d.parent_child && d.flybys.is_empty() && d.v_inf_departure_m_s == Vec3::ZERO);
}

/// 手計算の例（月 → 地球）: 同じ条件の時間の逆向き。月からの脱出は同じ接線成分（190.324061 m/s）と内向きの動径成分（−506.982197 m/s）で、
/// v∞ = 1 035.547198 m/s、月の高度 100 km の脱出の噴射 898.101973 m/s、地球の近点（高度 200 km の円）の到着の噴射は同じ 3 141.470264 m/s。
/// 値の出し方と許容は `hand_calculation_to_child` と同じ。
#[test]
fn hand_calculation_to_parent() {
    let t = 286_722.438_155_137_06;
    let depart = epoch("2030-01-01T00:00:00Z");
    let d = assemble(
        (CentralBody::Earth, CentralBody::Moon),
        Direction::ToParent,
        (lunar_orbit(), Some(leo())),
        literal_moon(),
        (depart, depart.plus_seconds(t)),
    )
    .expect("transfer");
    close(d.v_inf_departure_m_s.norm(), 1_035.547_198, 1e-5, "v-inf");
    close(d.departure.delta_v_m_s, 898.101_973, 1e-5, "escape");
    close(
        d.arrival.expect("arrival").delta_v_m_s,
        3_141.470_264,
        1e-5,
        "entry",
    );
    close(d.c3_m2_s2, 1_035.547_198_f64.powi(2), 1e-2, "C3 = v-inf^2");
    assert_eq!(d.v_inf_arrival_m_s, Vec3::ZERO);
    assert_eq!(d.departure.central, CentralBody::Moon);
}

/// 極限: 月が平均距離の円軌道（状態 r = (a, 0, 0)、v = (0, √(μ/a), 0)）で、飛行時間がホーマンの半周のとき、
/// 日付つきの結果は無日付のパッチドコニック（`patched_conic`。同じ軌道の端）の数値に一致する。
/// 半周は遠点に着く境（離心率が最小の楕円）で、同じ楕円・同じ速度の式なので違いは浮動小数の丸めだけ
/// （速さは 1e-9 の相対。`1 − e` の桁落ちで 1e-16 が 30 倍ほどになる余裕）。
#[test]
fn circular_moon_at_hohmann_time_reproduces_the_patched_conic() {
    let a = CentralBody::Moon.orbit_radius_m().expect("a");
    let circular = OrbitState {
        r_eci: Vec3::new(a, 0.0, 0.0),
        v_eci: Vec3::new(0.0, (MU_EARTH / a).sqrt(), 0.0),
    };
    let rel = |got: f64, want: f64, what: &str| close(got, want, 1e-9 * want.abs(), what);
    let depart = epoch("2030-01-01T00:00:00Z");

    let up = patched_conic(
        CentralBody::Earth,
        leo(),
        CentralBody::Moon,
        Some(lunar_orbit()),
    )
    .expect("patched");
    let d = assemble(
        (CentralBody::Earth, CentralBody::Moon),
        Direction::ToChild,
        (leo(), Some(lunar_orbit())),
        circular,
        (depart, depart.plus_seconds(up.transfer_time_s)),
    )
    .expect("dated");
    rel(d.departure.delta_v_m_s, up.departure.delta_v_m_s, "TLI");
    let (da, ua) = (d.arrival.expect("dated"), up.arrival.expect("undated"));
    rel(da.delta_v_m_s, ua.delta_v_m_s, "LOI");
    rel(da.v_inf_m_s.expect("v"), ua.v_inf_m_s.expect("v"), "v-inf");
    rel(d.c3_m2_s2, up.c3_m2_s2, "C3");

    let down = patched_conic(
        CentralBody::Moon,
        lunar_orbit(),
        CentralBody::Earth,
        Some(leo()),
    )
    .expect("patched");
    let d = assemble(
        (CentralBody::Earth, CentralBody::Moon),
        Direction::ToParent,
        (lunar_orbit(), Some(leo())),
        circular,
        (depart, depart.plus_seconds(down.transfer_time_s)),
    )
    .expect("dated");
    rel(
        d.departure.delta_v_m_s,
        down.departure.delta_v_m_s,
        "escape",
    );
    rel(
        d.arrival.expect("dated").delta_v_m_s,
        down.arrival.expect("undated").delta_v_m_s,
        "entry",
    );
    rel(d.c3_m2_s2, down.c3_m2_s2, "C3");
}

/// 時間の式の往復: 古典の式（楕円は E − e sin E、双曲線は e sinh F − F。このモジュールの桁落ちを避けた形とは別）で
/// 離心率 e の円錐曲線の時間を出し、解が e に戻る。放物線（e = 1）は Barker の式の値 177 734.420566 s
/// （D² = (R − q)/q、T = ½√(p³/μ)(D + D³/3)、p = 2q）。放物線の式を使う幅が |e − 1| < 1e-12 で、その中は時間が一定なので解は幅の分だけ動く
/// （古典の式の丸めは相対 1e-14）。e の許容はその幅の 2 倍の 2e-12、`p = q (1 + e)` はその `q` 倍。
#[test]
fn the_time_equation_round_trips_for_ellipses_parabola_and_hyperbolas() {
    let (q, r) = (R_EARTH + 200e3, literal_moon().r_eci.norm());
    for (e, t) in [
        (0.99, 196_347.400_606_047_04),
        (1.0, 177_734.420_566_002_23),
        (1.3, 76_336.432_873_712_8),
        (2.0, 45_890.397_481_122_345),
    ] {
        let c = solve_conic(MU_EARTH, q, r, t).expect("conic");
        close(c.e, e, 2e-12, "eccentricity");
        close(c.p, q * (1.0 + e), 2e-12 * q, "semi-latus rectum");
        // 時間の式を戻して合う（相対 1e-12）
        close(
            time_from_periapsis_s(MU_EARTH, q, r, c.e),
            t,
            1e-12 * t,
            "time",
        );
    }
}

/// 誤り: 半周より長い（遠点を過ぎる）・短すぎる・月が近点より内側・子 → 親で到着の軌道が無い・親子でない 2 天体。
#[test]
fn unsupported_cases_are_stated_errors() {
    let depart = epoch("2030-01-01T00:00:00Z");
    let run = |tof_s: f64, capture: Option<Apsides>, dir: Direction| {
        assemble(
            (CentralBody::Earth, CentralBody::Moon),
            dir,
            (leo(), capture),
            literal_moon(),
            (depart, depart.plus_seconds(tof_s)),
        )
    };
    let text = |r: Result<DatedTransfer, AstroError>| r.expect_err("error").to_string();
    // ホーマンの半周は約 5 日（q = 6 578 km、R = 377 624 km）。6 日は遠点を過ぎる
    let long = text(run(6.0 * 86_400.0, Some(lunar_orbit()), Direction::ToChild));
    assert!(
        long.contains("arrival after the apoapsis is not supported"),
        "{long}"
    );
    // 10 分では離心率の上限（1000）でも届かない
    let short = text(run(600.0, Some(lunar_orbit()), Direction::ToChild));
    assert!(short.contains("too short"), "{short}");
    let missing = text(run(3.0 * 86_400.0, None, Direction::ToParent));
    assert!(missing.contains("requires an arrival orbit"), "{missing}");
    let inside = assemble(
        (CentralBody::Earth, CentralBody::Moon),
        Direction::ToChild,
        (Apsides::circular(4.0e8), None),
        literal_moon(),
        (depart, depart.plus_seconds(3.0 * 86_400.0)),
    );
    assert!(text(inside).contains("must be below the distance of the moon"));
    let pair = dated_parent_child_transfer(
        CentralBody::Earth,
        leo(),
        CentralBody::Mars,
        None,
        depart,
        depart.plus_seconds(3.0 * 86_400.0),
    );
    assert!(text(pair).contains("not a parent and child pair"));
    assert!(is_parent_child(CentralBody::Moon, CentralBody::Earth));
    assert!(is_parent_child(CentralBody::Earth, CentralBody::Moon));
    assert!(!is_parent_child(CentralBody::Earth, CentralBody::Mars));
    assert!(!is_parent_child(CentralBody::Earth, CentralBody::Earth));
}

/// 暦から取った月（解析式）で、月の近地点と遠地点に着く日の違い。同じ 4 日の飛行時間・同じ高度 200 km の駐車軌道・同じ捕獲の軌道。
///
/// 期待（解析で先に決めた向き）:
/// - 出発の噴射: 同じ時間で着くには、遠いほど（遠地点）速く出る必要がある（Kepler の時間は同じ近点で遠点が遠いほど長い。
///   時間を揃えるには遠い方の離心率が大きく、近点の速さ √(μ(1 + e)/q) が大きい）。近地点に着く方が出発の噴射は小さい。
/// - 到着の超過速度・捕獲の噴射: 月は近地点で速く（角運動量の保存で v ∝ 1/r に近い）、到着する機は近点の角運動量
///   h = q v_p でほぼ決まる接線成分 h/R が小さく（R が大きいほどさらに小さい）、動径成分が主になる。月が速い（近地点）ほど
///   機の接線成分（小さい）との差が開き、v∞ は近地点で大きくなる。したがって捕獲の噴射は近地点に着く方が大きい。
/// - 全体（出発 + 捕獲）は、2 つの効果が逆向きなので、ここでは向きを言わず、各項の向きだけを確かめる。
#[test]
fn perigee_and_apogee_arrivals_differ_as_expected() {
    // 2030-01 の 1 か月を 1 時間刻みで走査して、地心距離が最小・最大の時刻を取る（暦の同じ関数から）
    let start = epoch("2030-01-01T00:00:00Z");
    let dist = |h: f64| {
        CentralBody::Moon
            .state_about_parent(start.plus_seconds(h * 3600.0))
            .expect("state")
            .r_eci
            .norm()
    };
    let hours = || 0..(28 * 24);
    let perigee_h = hours()
        .min_by(|a, b| dist(f64::from(*a)).total_cmp(&dist(f64::from(*b))))
        .expect("min");
    let apogee_h = hours()
        .max_by(|a, b| dist(f64::from(*a)).total_cmp(&dist(f64::from(*b))))
        .expect("max");
    let (r_perigee, r_apogee) = (dist(f64::from(perigee_h)), dist(f64::from(apogee_h)));
    // 近地点は約 357 000 km、遠地点は約 407 000 km の範囲（月の近地点・遠地点の変動の範囲）
    assert!(
        r_perigee < 372e6 && r_apogee > 396e6,
        "{r_perigee} {r_apogee}"
    );

    let solve = |h: i32| {
        let arrive = start.plus_seconds(f64::from(h) * 3600.0);
        dated_parent_child_transfer(
            CentralBody::Earth,
            leo(),
            CentralBody::Moon,
            Some(lunar_orbit()),
            arrive.plus_seconds(-4.0 * 86_400.0),
            arrive,
        )
        .expect("transfer")
    };
    let (near, far) = (solve(perigee_h), solve(apogee_h));
    assert!(
        near.departure.delta_v_m_s < far.departure.delta_v_m_s,
        "TLI"
    );
    assert!(
        near.v_inf_arrival_m_s.norm() > far.v_inf_arrival_m_s.norm(),
        "v-inf"
    );
    assert!(
        near.arrival.expect("c").delta_v_m_s > far.arrival.expect("c").delta_v_m_s,
        "LOI"
    );
    // 月の軌道面は赤道に対して 18〜29° ほど傾く。赤緯は月の位置の赤緯
    for d in [&near, &far] {
        assert!(d.departure_declination_rad.abs() < 30f64.to_radians());
    }
}

/// 離心率が上限（`MAX_ECCENTRICITY`）を超える解は、区間の広げ方の端数で成功として返さずエラーにする。
#[test]
fn an_eccentricity_above_the_limit_is_an_error() {
    let (q, r) = (R_EARTH + 300e3, 384_400e3);
    for e in [
        1.01 * MAX_ECCENTRICITY,
        1.02 * MAX_ECCENTRICITY,
        1.5 * MAX_ECCENTRICITY,
    ] {
        let tof = time_from_periapsis_s(MU_EARTH, q, r, e);
        let res = solve_conic(MU_EARTH, q, r, tof);
        assert!(res.is_err(), "e = {e}: {res:?}");
    }
}

/// 子 → 親は出発の日にだけ子の状態を読む（到着の日は読まない）。親 → 子は到着の日にだけ読む。地球は暦の天体でないので含めない。
/// 速度は ±60 s の中心差分なので、その前後の位置も読む。
#[test]
fn the_child_transfer_reads_only_the_day_it_takes_the_child_state() {
    use crate::ephem::{Body, EphemerisSource};
    let (depart, arrive) = (Epoch { j2000_s: 0.0 }, Epoch { j2000_s: 86_400.0 });
    let bodies = (CentralBody::Earth, CentralBody::Moon);
    let analytic = |_: Body, _: Epoch| EphemerisSource::Analytic;
    let around = |t: Epoch| {
        vec![
            (Body::Moon, t),
            (Body::Moon, t.plus_seconds(-60.0)),
            (Body::Moon, t.plus_seconds(60.0)),
        ]
    };
    assert_eq!(
        child_reads(bodies, Direction::ToParent, (depart, arrive), &analytic),
        around(depart)
    );
    assert_eq!(
        child_reads(bodies, Direction::ToChild, (depart, arrive), &analytic),
        around(arrive)
    );
}

/// 月の部分表が到着の前後 30 s だけを覆うと、速度の中心差分（±60 s）は表の外の解析式の位置を読むので、出所は解析式。
/// 表が到着の後ろへ 90 s 覆えば、速度は表の中の片側差分だけで求まるので DE440 のまま。
#[test]
fn the_points_of_the_velocity_difference_decide_the_source_too() {
    use crate::ephem::{Body, EphemerisSource};
    let (depart, arrive) = (Epoch { j2000_s: 0.0 }, Epoch { j2000_s: 86_400.0 });
    let bodies = (CentralBody::Earth, CentralBody::Moon);
    let all_de440 = |reads: &[(Body, Epoch)], src: &dyn Fn(Body, Epoch) -> EphemerisSource| {
        reads
            .iter()
            .all(|(b, t)| src(*b, *t) == EphemerisSource::De440)
    };
    let table = |from: f64, to: f64| {
        move |_: Body, e: Epoch| {
            if (from..=to).contains(&(e.j2000_s - arrive.j2000_s)) {
                EphemerisSource::De440
            } else {
                EphemerisSource::Analytic
            }
        }
    };
    let narrow = table(-30.0, 30.0);
    let reads = child_reads(bodies, Direction::ToChild, (depart, arrive), &narrow);
    assert!(!all_de440(&reads, &narrow), "{reads:?}");
    let after = table(-30.0, 90.0);
    let reads = child_reads(bodies, Direction::ToChild, (depart, arrive), &after);
    assert!(all_de440(&reads, &after), "{reads:?}");
}
