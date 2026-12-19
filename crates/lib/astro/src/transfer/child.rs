//! 日付を決めた、天体とその子の天体の間の遷移（地球 ⇄ 月など。親が子を回らせている関係）。
//!
//! 惑星間の遷移（[`super::dated`]）と違い、遷移の軌道は**親のまわり**にあり、片方の端が駐車軌道の近点から始まる（または近点に着く）。
//! そのため Lambert（2 点と時間）ではなく、親のまわりの円錐曲線を次の条件で求める:
//!
//! - 近点の半径 `q` = 親のまわりの駐車軌道（出発）か到着の軌道（到着）の近点の半径。
//! - 子の軌道の半径 `R = |r_子|`（子の日付の位置。親の中心から。[`CentralBody::state_about_parent`]）に、ちょうど飛行時間
//!   `T = 到着 − 出発` で着く（子 → 親は、`R` から近点まで `T` で下りる）。未知数は離心率 `e` ひとつで、
//!   近点からの時間 `t(e; q, R)` が `T` に等しいという Kepler の時間の式を、区間を挟んだ二分法で解く（楕円・放物線・双曲線）。
//! - 遷移の面は子の軌道の面（子の位置・速度 `r_子`、`v_子` を含む面）で、順行。出発の駐車軌道もこの面にあるとみなす（面の変更は数えない）。
//!
//! 子の端: 円錐曲線の `R` での速度ベクトルと子の速度の差が超過速度 `v∞`。子の近くの噴射は双曲線の近点の噴射
//! （[`super::patched::capture_burn`]。惑星間と同じ式）。親の端: 近点の速さ − 駐車軌道（到着の軌道）の近点の速さ（無日付の遷移と同じ）。
//!
//! **到着が遠点を過ぎる遷移は扱わない**: 近点の半径 `q` と `R` を結ぶ最小エネルギーの楕円（ホーマン）の半周より長い飛行時間は、
//! 遠点を回って戻る経路になるので `InvalidInput` にする。短い方は離心率が [`MAX_ECCENTRICITY`] を超えない範囲（それより短い時間は誤り）。
//! 子の影響圏の通過は飛ばない（子の中心に向ける）・巡航中の第三の天体（太陽など）の摂動は無い・出発の駐車軌道は遷移の面にあるとみなす。

use super::dated::{DatedTransfer, LambertArc, check_dates};
use super::patched::{PatchedBurn, capture_burn};
use super::{Apsides, check_mu, vis_viva_m_s};
use crate::AstroError;
use crate::constants::SECONDS_PER_DAY;
use crate::ephem::{Body, CentralBody, Ephemeris, EphemerisSource, orientation::pole_eci};
use crate::math::{Vec3, bisect};
use crate::state::OrbitState;
use crate::time::Epoch;

/// 解く離心率の上限（これより短い飛行時間は誤り。近点の速さは `√(μ (1 + e) / q)` で、低軌道の地球では 200 km/s を超える）。
pub const MAX_ECCENTRICITY: f64 = 1000.0;

/// 遠点に着く飛行時間（ホーマンの半周）と比べる相対の許容（日付の丸め・式の丸めで境が揺れないための幅。この幅の中は遠点に着くものとして解く）。
const APOAPSIS_TOLERANCE: f64 = 1e-9;

/// 2 つの天体が親子（片方がもう片方の親）か。**親子の判定はここだけ**。
pub fn is_parent_child(a: CentralBody, b: CentralBody) -> bool {
    a != b && (a.parent() == Some(b) || b.parent() == Some(a))
}

/// 遷移の向き。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    /// 親 → 子（駐車軌道の近点から子の位置へ上がる）
    ToChild,
    /// 子 → 親（子の位置から到着の近点へ下りる）
    ToParent,
}

/// 近点から半径 `r` までの時間 [s]（近点の半径 `q`、離心率 `e`、`μ`。`r > q`、楕円は遠点が `r` 以上）。
/// 近点と `r` の間（上り）。子 → 親の下りは同じ時間。
fn time_from_periapsis_s(mu: f64, q: f64, r: f64, e: f64) -> f64 {
    if (e - 1.0).abs() < 1e-12 {
        // 放物線（Barker の式）: p = 2q、D = tan(θ/2) = √((r − q)/q)
        let d = ((r - q) / q).sqrt();
        return 0.5 * (8.0 * q * q * q / mu).sqrt() * (d + d * d * d / 3.0);
    }
    // 偏近点角（離心近点角 E・双曲線の F）の半分の正弦: s = |1 − e|(r − q) / (2 q e)（`1 − cos E`、`cosh F − 1` の半分）。差を取らずに作る
    let s = ((1.0 - e).abs() * (r - q) / (2.0 * q * e)).max(0.0);
    let a = q / (1.0 - e).abs();
    let n = crate::kepler::mean_motion_rad_s(mu, a);
    if e < 1.0 {
        let big_e = 2.0 * s.sqrt().min(1.0).asin();
        (e_minus_sin(big_e) + (1.0 - e) * big_e.sin()) / n
    } else {
        let big_f = 2.0 * s.sqrt().asinh();
        (sinh_minus_x(big_f) + (e - 1.0) * big_f.sinh()) / n
    }
}

/// `x − sin x`（小さい `x` は級数。差の桁落ちを避ける）。
fn e_minus_sin(x: f64) -> f64 {
    if x.abs() > 0.5 {
        return x - x.sin();
    }
    let x2 = x * x;
    let mut term = x * x2 / 6.0;
    let mut sum = 0.0;
    for k in 1..12 {
        sum += term;
        let m = 2.0 * f64::from(k) + 2.0;
        term *= -x2 / (m * (m + 1.0));
    }
    sum
}

/// `sinh x − x`（小さい `x` は級数）。
fn sinh_minus_x(x: f64) -> f64 {
    if x.abs() > 0.5 {
        return x.sinh() - x;
    }
    let x2 = x * x;
    let mut term = x * x2 / 6.0;
    let mut sum = 0.0;
    for k in 1..12 {
        sum += term;
        let m = 2.0 * f64::from(k) + 2.0;
        term *= x2 / (m * (m + 1.0));
    }
    sum
}

/// 親のまわりの遷移の円錐曲線（近点の半径 `q` で、半径 `R` に飛行時間 `T` で着く）。
#[derive(Debug, Clone, Copy, PartialEq)]
struct Conic {
    /// 離心率
    e: f64,
    /// `R` での真近点角の大きさ [rad]（`0..=π`）
    theta: f64,
    /// 半直弦 `q (1 + e)` [m]
    p: f64,
}

impl Conic {
    /// 近点の速さ [m/s]。
    fn periapsis_speed(&self, mu: f64) -> f64 {
        (mu / self.p).sqrt() * (1.0 + self.e)
    }
}

/// 近点の半径 `q`・半径 `r`・飛行時間 `tof` から円錐曲線を解く。遠点を過ぎる長さ・短すぎる時間・`r ≤ q` は `InvalidInput`。
fn solve_conic(mu: f64, q: f64, r: f64, tof: f64) -> Result<Conic, AstroError> {
    if r.is_nan() || q.is_nan() || r <= q {
        return Err(AstroError::InvalidInput(format!(
            "The periapsis radius ({:.0} km) must be below the distance of the moon on its date ({:.0} km)",
            q / 1e3,
            r / 1e3
        )));
    }
    let e_min = (r - q) / (r + q);
    let half_period = super::half_period_of_semi_major_axis_s(mu, 0.5 * (q + r));
    if tof > half_period * (1.0 + APOAPSIS_TOLERANCE) {
        return Err(AstroError::InvalidInput(format!(
            "The time of flight ({:.2} days) is longer than the half period of the minimum-energy ellipse between the two radii ({:.2} days); arrival after the apoapsis is not supported",
            tof / SECONDS_PER_DAY,
            half_period / SECONDS_PER_DAY
        )));
    }
    let e = if tof >= half_period * (1.0 - APOAPSIS_TOLERANCE) {
        e_min
    } else {
        bracket_and_solve(mu, q, r, tof, e_min)?
    };
    let p = q * (1.0 + e);
    let cos_theta = ((p / r - 1.0) / e).clamp(-1.0, 1.0);
    Ok(Conic {
        e,
        theta: cos_theta.acos(),
        p,
    })
}

/// 時間が `tof` になる離心率を、`e_min`（遠点に着く）から広げた区間で二分法で解く（時間は `e` に単調に減る）。
fn bracket_and_solve(mu: f64, q: f64, r: f64, tof: f64, e_min: f64) -> Result<f64, AstroError> {
    let f = |e: f64| time_from_periapsis_s(mu, q, r, e) - tof;
    let mut hi = e_min + 1.0;
    while f(hi) > 0.0 {
        if hi >= MAX_ECCENTRICITY {
            return Err(AstroError::InvalidInput(format!(
                "The time of flight ({:.1} minutes) is too short: it needs an eccentricity above {MAX_ECCENTRICITY} (periapsis speed above {:.0} km/s)",
                tof / 60.0,
                (mu * (1.0 + MAX_ECCENTRICITY) / q).sqrt() / 1e3
            )));
        }
        hi = e_min + 2.0 * (hi - e_min);
    }
    let e = bisect(f, e_min, hi, 1e-15, 400).ok_or_else(|| {
        AstroError::InvalidInput("The transfer conic could not be solved".to_owned())
    })?;
    // 区間は倍々に広げるので、上限を超えた端で見つかる解がある。上限を超える離心率は誤りにそろえる。
    if e > MAX_ECCENTRICITY {
        return Err(AstroError::InvalidInput(format!(
            "The time of flight ({:.1} minutes) is too short: it needs an eccentricity above {MAX_ECCENTRICITY} (periapsis speed above {:.0} km/s)",
            tof / 60.0,
            (mu * (1.0 + MAX_ECCENTRICITY) / q).sqrt() / 1e3
        )));
    }
    Ok(e)
}

/// 子の状態 `child`（親の中心から）の面の基底（半径方向 `r̂`、順行の横方向 `t̂ = n̂ × r̂`、面の法線 `n̂`）。
fn plane_basis(child: &OrbitState) -> Result<(Vec3, Vec3, Vec3), AstroError> {
    let normal = child.r_eci.cross(child.v_eci).normalized();
    let radial = child.r_eci.normalized();
    match (normal, radial) {
        (Some(n), Some(r)) => Ok((r, n.cross(r), n)),
        _ => Err(AstroError::InvalidInput(
            "The state of the moon does not define an orbit plane".to_owned(),
        )),
    }
}

/// 円錐曲線の端の状態（面の中）。
struct Ends {
    /// 親のまわりの近点（半径 `q`）の状態
    periapsis: OrbitState,
    /// 近点の速さ [m/s]
    v_p: f64,
    /// 子の位置での円錐曲線の速度（上りは外向き、下りは内向き）[m/s]
    v_at_child: Vec3,
}

/// 円錐曲線 `conic`（近点の半径 `q`）の両端の状態。近点は、親 → 子は子の位置の `θ` 後ろ、子 → 親は `θ` 先（順行）。
fn conic_ends(
    mu: f64,
    q: f64,
    conic: &Conic,
    direction: Direction,
    (radial, tangential, normal): (Vec3, Vec3, Vec3),
) -> Ends {
    let (sin_t, cos_t) = conic.theta.sin_cos();
    let v_scale = (mu / conic.p).sqrt();
    let v_p = conic.periapsis_speed(mu);
    let sign = match direction {
        Direction::ToChild => -1.0,
        Direction::ToParent => 1.0,
    };
    let periapsis_dir = radial * cos_t + tangential * (sign * sin_t);
    let v_radial = -sign * v_scale * conic.e * sin_t;
    Ends {
        periapsis: OrbitState {
            r_eci: periapsis_dir * q,
            v_eci: normal.cross(periapsis_dir) * v_p,
        },
        v_p,
        v_at_child: radial * v_radial + tangential * (v_scale * (1.0 + conic.e * cos_t)),
    }
}

/// 親のまわりの軌道（親 → 子は出発の駐車軌道、子 → 親は到着の軌道で、無ければエラー）。
fn parent_orbit(
    direction: Direction,
    parking: Apsides,
    capture: Option<Apsides>,
) -> Result<Apsides, AstroError> {
    match (direction, capture) {
        (Direction::ToChild, _) => Ok(parking),
        (Direction::ToParent, Some(c)) => Ok(c),
        (Direction::ToParent, None) => Err(AstroError::InvalidInput(
            "A transfer back to the parent body requires an arrival orbit".to_owned(),
        )),
    }
}

/// 解いた遷移の両端（噴射・円錐曲線の端の速度・超過速度・赤緯）。`DatedTransfer` の元。
struct Solved {
    departure: PatchedBurn,
    arrival: Option<PatchedBurn>,
    c3_m2_s2: f64,
    /// 弧の出発の状態と速度、到着の状態と速度
    from: (OrbitState, Vec3),
    to: (OrbitState, Vec3),
    declination_rad: f64,
    /// 出発・到着の超過速度ベクトル（親のまわりを飛ばない端は零）
    v_inf: (Vec3, Vec3),
}

/// 親と子の遷移の円錐曲線を解いて、両端の噴射と超過速度にする（暦を引かない本体。テストは子の状態を直接渡す）。
/// `parking` は**出発の天体の**駐車軌道（親 → 子は親のまわり、子 → 親は子のまわり）、
/// `capture` は到着の天体の軌道（親 → 子は子のまわり、子 → 親は親のまわり。子 → 親では必須）。
fn solve(
    (parent, child): (CentralBody, CentralBody),
    direction: Direction,
    (parking, capture): (Apsides, Option<Apsides>),
    child_state: OrbitState,
    (depart, arrive): (Epoch, Epoch),
) -> Result<Solved, AstroError> {
    let mu = parent.gm();
    check_mu(mu)?;
    let parent_orbit = parent_orbit(direction, parking, capture)?;
    let basis = plane_basis(&child_state)?;
    let q = parent_orbit.periapsis_m;
    let conic = solve_conic(
        mu,
        q,
        child_state.r_eci.norm(),
        arrive.seconds_since(depart),
    )?;
    let ends = conic_ends(mu, q, &conic, direction, basis);
    let v_inf = ends.v_at_child - child_state.v_eci;
    let parent_burn = PatchedBurn {
        central: parent,
        radius_m: q,
        v_inf_m_s: None,
        delta_v_m_s: (ends.v_p - vis_viva_m_s(mu, q, parent_orbit.semi_major_axis_m())).abs(),
    };
    let child_burn = |orbit: Apsides| capture_burn(child, v_inf.norm(), orbit);
    let p = ends.periapsis;
    let at_child = (child_state, ends.v_at_child);
    Ok(match direction {
        // 出発は親の近点の噴射。赤緯は、子の位置に届く面の最小の傾斜角（子の到着の日の親の赤道に対する赤緯）
        Direction::ToChild => Solved {
            departure: parent_burn,
            arrival: capture.map(child_burn),
            c3_m2_s2: ends.v_p * ends.v_p - 2.0 * mu / q,
            from: (p, p.v_eci),
            to: at_child,
            declination_rad: basis
                .0
                .dot(pole_eci(parent, arrive))
                .clamp(-1.0, 1.0)
                .asin(),
            v_inf: (Vec3::ZERO, v_inf),
        },
        // 出発は子からの脱出の双曲線。赤緯は漸近線の赤緯（子の赤道に対して）
        Direction::ToParent => Solved {
            departure: child_burn(parking),
            arrival: Some(parent_burn),
            c3_m2_s2: v_inf.norm_squared(),
            from: at_child,
            to: (p, p.v_eci),
            declination_rad: v_inf.normalized().map_or(0.0, |u| {
                u.dot(pole_eci(child, depart)).clamp(-1.0, 1.0).asin()
            }),
            v_inf: (v_inf, Vec3::ZERO),
        },
    })
}

/// 親と子の遷移が位置を読む（天体, 日時）の組。子の状態（[`CentralBody::state_about_parent`]）を取る日
/// （親 → 子は到着、子 → 親は出発。[`dated_parent_child_transfer`]）の親と子の位置と、速度の差分が読む前後の位置
/// （[`CentralBody::state_about_parent_reads`]）。反対側の日は読まない。`source` は天体と日時の暦の出所。
fn child_reads(
    (_, child): (CentralBody, CentralBody),
    direction: Direction,
    (depart, arrive): (Epoch, Epoch),
    source: &dyn Fn(Body, Epoch) -> EphemerisSource,
) -> Vec<(Body, Epoch)> {
    let day = match direction {
        Direction::ToChild => arrive,
        Direction::ToParent => depart,
    };
    child.state_about_parent_reads(day, source)
}

/// 親と子の遷移（[`solve`] の結果を [`DatedTransfer`] にする。暦の出所は出発・到着の日から）。
fn assemble(
    bodies: (CentralBody, CentralBody),
    direction: Direction,
    orbits: (Apsides, Option<Apsides>),
    child_state: OrbitState,
    (depart, arrive): (Epoch, Epoch),
) -> Result<DatedTransfer, AstroError> {
    let s = solve(bodies, direction, orbits, child_state, (depart, arrive))?;
    let tof = arrive.seconds_since(depart);
    let eph = Ephemeris::registered();
    let reads = child_reads(bodies, direction, (depart, arrive), &|b, e| {
        eph.source_for(b, e)
    });
    let all_de440 = eph.source_for_reads(&reads) == EphemerisSource::De440;
    Ok(DatedTransfer {
        departure: s.departure,
        arrival: s.arrival,
        c3_m2_s2: s.c3_m2_s2,
        v_inf_departure_m_s: s.v_inf.0,
        v_inf_arrival_m_s: s.v_inf.1,
        flybys: Vec::new(),
        legs: vec![LambertArc {
            parent: bodies.0,
            transfer_time_s: tof,
            from_state: s.from.0,
            to_state: s.to.0,
            v_departure_m_s: s.from.1,
            v_arrival_m_s: s.to.1,
        }],
        departure_declination_rad: s.declination_rad,
        transfer_time_s: tof,
        parent: bodies.0,
        cruise_state: OrbitState {
            r_eci: s.from.0.r_eci,
            v_eci: s.from.1,
        },
        ephemeris: if all_de440 {
            EphemerisSource::De440
        } else {
            EphemerisSource::Analytic
        },
        parent_child: true,
    })
}

/// 天体 `from` の軌道 `parking` から、日付 `depart` に出発して `arrive` に天体 `to` に着く遷移（`capture` は到着の軌道。
/// 親 → 子では `None` なら捕獲しない）。`from` と `to` は親子の関係（[`is_parent_child`]）でなければならない。
/// 子の位置・速度はその日（親 → 子は到着の日、子 → 親は出発の日）の暦から取る。
/// 出発・到着の日付が暦の外・順序が逆・遠点を過ぎる長さの飛行時間・離心率の上限を超える短さのときはエラー（モジュールの説明）。
pub fn dated_parent_child_transfer(
    from: CentralBody,
    parking: Apsides,
    to: CentralBody,
    capture: Option<Apsides>,
    depart: Epoch,
    arrive: Epoch,
) -> Result<DatedTransfer, AstroError> {
    if !is_parent_child(from, to) {
        return Err(AstroError::InvalidInput(format!(
            "A dated transfer between {from:?} and {to:?} is not a parent and child pair"
        )));
    }
    parking.check()?;
    if let Some(c) = capture {
        c.check()?;
    }
    check_dates(depart, arrive)?;
    let (direction, parent, child) = if to.parent() == Some(from) {
        (Direction::ToChild, from, to)
    } else {
        (Direction::ToParent, to, from)
    };
    let day = match direction {
        Direction::ToChild => arrive,
        Direction::ToParent => depart,
    };
    let state = child
        .state_about_parent(day)
        .ok_or(AstroError::NotSiblingBodies { from, to })?;
    assemble(
        (parent, child),
        direction,
        (parking, capture),
        state,
        (depart, arrive),
    )
}

#[cfg(test)]
mod tests;
