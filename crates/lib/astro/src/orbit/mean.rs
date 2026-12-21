//! 接触要素から平均の長半径を求める（J2 の短周期項を 1 次で引く）。推力を入れた伝播が「目標の高度に着いたか」を
//! 判定するのに使う（接触の長半径は LEO で J2 により ±10 km ほど振れる）。
//!
//! Brouwer の 1 次の短周期項（Vallado, *Fundamentals of Astrodynamics and Applications*, 4th ed., §9.6 の
//! 平均 ⇄ 接触の換算）: `a_sp = (J2 R²/a) [ (3cos²i − 1)/2 · ((a/r)³ − (1 − e²)^(−3/2)) + (3/2) sin²i (a/r)³ cos 2u ]`、
//! `a_平均 = a_接触 − a_sp`。右辺は接触要素で評価する（誤差は J2² の程度）。傾斜角・昇交点からの引数は中心天体の赤道に対して測る
//! （地球は ECI の赤道。それ以外は元期の自転軸を z にした赤道座標系。[`super::mean_to_osculating_state`] と同じ）。

use super::{
    KeplerElements, OrbitState, elements_to_state, mean_motion_rad_s, osculating_elements,
};
use crate::AstroError;
use crate::ephem::CentralBody;
use crate::ephem::orientation::equatorial_frame;
use crate::force::{ForceConfig, GravityModel};
use crate::math::Vec3;
use crate::time::Epoch;
use core::f64::consts::TAU;

/// 周回平均の要素を求めるときの 1 周のサンプルの数。
const AVERAGE_SAMPLES: usize = 72;

/// 平均の長半径 [m]。`with_j2` が偽（点質量の重力）なら接触の長半径のまま。
///
/// 月などの地球以外では、J2 の短周期項の傾斜角と `cos 2u` を元期 `epoch` の自転軸を z にした赤道座標系で測る
/// （ECI の z 軸を基準にすると、月の自転軸との 22° のずれで長半径が数十 m ずれる）。
pub fn mean_semi_major_axis_m(
    central: CentralBody,
    epoch: Epoch,
    state: &OrbitState,
    with_j2: bool,
) -> Result<f64, AstroError> {
    let el = osculating_elements(state, central.gm())?;
    if !with_j2 {
        return Ok(el.a_m);
    }
    let eq = in_equatorial_frame(central, epoch, state);
    let el_eq = osculating_elements(&eq, central.gm())?;
    let r = eq.r_eci.norm();
    let ar3 = (el.a_m / r).powi(3);
    let sp = short_period_delta_a_m(
        central.j2(),
        central.radius_m(),
        &el_eq,
        ar3,
        cos_two_u(&eq),
    );
    Ok(el.a_m - sp)
}

/// 状態を中心天体の赤道座標系（地球は ECI のまま。それ以外は元期の自転軸が z）の向きにする。
fn in_equatorial_frame(central: CentralBody, epoch: Epoch, state: &OrbitState) -> OrbitState {
    if central == CentralBody::Earth {
        return *state;
    }
    let rot = equatorial_frame(central, epoch);
    OrbitState {
        r_eci: rot.mul_vec(state.r_eci),
        v_eci: rot.mul_vec(state.v_eci),
    }
}

/// J2 の 1 次の短周期項のうち長半径の分（接触 − 平均）[m]。`el` は項を評価する点の長半径・離心率・傾斜角、
/// `ar3` は `(a/r)³`、`cos2u` は `cos 2u`（`u` は昇交点からの引数）。**長半径の短周期項の式はここだけ**
/// （[`mean_semi_major_axis_m`] と、全要素の換算 `short_period` が使う）。
pub(super) fn short_period_delta_a_m(
    j2: f64,
    re: f64,
    el: &KeplerElements,
    ar3: f64,
    cos2u: f64,
) -> f64 {
    let (si, ci) = el.i_rad.sin_cos();
    let eta3 = (1.0 - el.e * el.e).powf(-1.5);
    let k = j2 * re.powi(2) / el.a_m;
    k * ((3.0 * ci * ci - 1.0) / 2.0 * (ar3 - eta3) + 1.5 * si * si * ar3 * cos2u)
}

/// 平均要素（[`super::Propagator::J2`] の要素の意味）→ 接触の位置・速度。長半径だけ J2 の短周期項を足す
/// （[`mean_semi_major_axis_m`] の逆。ほかの要素の短周期項は小さいので平均のまま）。推力を入れた伝播の始めの状態に使う。
pub fn osculating_state_from_mean(
    central: CentralBody,
    epoch: Epoch,
    mean: &KeplerElements,
) -> Result<OrbitState, AstroError> {
    let mu = central.gm();
    let mut el = *mean;
    let mut state = elements_to_state(&el, mu);
    for _ in 0..3 {
        let a_mean = mean_semi_major_axis_m(central, epoch, &state, true)?;
        el.a_m += mean.a_m - a_mean;
        state = elements_to_state(&el, mu);
    }
    Ok(state)
}

/// 状態 `state`（元期 `epoch`）の近似の平均要素: 長半径は [`mean_semi_major_axis_m`]、離心率と近点引数は
/// 力 `forces` で 1 周だけ伝播した接触の離心率ベクトルの平均（J2 の短周期項は 1 周で平均すると消える）、
/// 傾斜角・RAAN は接触のまま、平均近点角は位置の昇交点からの引数 − 近点引数（離心率が小さい近似）。
/// 推力を入れた伝播の終わりの軌道を、J2 の平均要素の軌道（[`super::Propagator::J2`]）として続けるのに使う。
pub fn orbit_averaged_elements(
    central: CentralBody,
    forces: &ForceConfig,
    epoch: Epoch,
    state: &OrbitState,
) -> Result<KeplerElements, AstroError> {
    let mu = central.gm();
    let osc = osculating_elements(state, mu)?;
    let with_j2 = forces.gravity != GravityModel::PointMass;
    let a = mean_semi_major_axis_m(central, epoch, state, with_j2)?;
    let period = TAU / mean_motion_rad_s(mu, a);
    let times: Vec<f64> = (0..AVERAGE_SAMPLES)
        .map(|k| period * k as f64 / AVERAGE_SAMPLES as f64)
        .collect();
    let states = super::numerical::states_at(central, forces, epoch, *state, &times)?;
    let mut e_vec = Vec3::ZERO;
    for s in &states {
        let h = s.r_eci.cross(s.v_eci);
        e_vec += s.v_eci.cross(h) / mu - s.r_eci / s.r_eci.norm();
    }
    e_vec = e_vec / AVERAGE_SAMPLES as f64;
    let h = state.orbit_normal();
    let node = Vec3::Z.cross(h).normalized().unwrap_or(Vec3::X);
    let in_plane = |x: Vec3| h.dot(node.cross(x)).atan2(node.dot(x));
    let e = e_vec.norm();
    let argp = if e > 1e-12 {
        in_plane(e_vec).rem_euclid(TAU)
    } else {
        0.0
    };
    let u = in_plane(state.r_eci);
    Ok(KeplerElements {
        a_m: a,
        e,
        argp_rad: argp,
        mean_anomaly_rad: (u - argp).rem_euclid(TAU),
        ..osc
    })
}

/// `cos 2u`（`u` は昇交点からの引数）。
fn cos_two_u(state: &OrbitState) -> f64 {
    let h = state.orbit_normal();
    let node = Vec3::Z.cross(h).normalized().unwrap_or(Vec3::X);
    let r = state.r_eci;
    let (x, y) = (r.dot(node), r.dot(h.cross(node)));
    let n2 = x * x + y * y;
    if n2 > 0.0 { (x * x - y * y) / n2 } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::force::{ForceConfig, GravityModel};
    use crate::orbit::{OrbitElements, OrbitSpec, Propagator};
    use crate::time::Epoch;
    use sat_units::typed::Qty;

    /// J2 だけの数値伝播で、接触の長半径は ±9 km 振れるが、平均の長半径はほぼ一定（1 周で 100 m 以内）。
    #[test]
    fn mean_semi_major_axis_is_steady_under_j2() {
        let a = 6_928_137.0;
        let spec = OrbitSpec::new(
            Epoch { j2000_s: 0.0 },
            OrbitElements::with_defaults(
                Qty::from_raw(a),
                Qty::from_raw(97.6_f64.to_radians()),
                None,
                None,
                None,
                None,
            ),
            Propagator::Numerical {
                forces: ForceConfig::gravity_only(GravityModel::J2),
            },
        );
        let times: Vec<f64> = (0..=60).map(|k| k as f64 * 100.0).collect();
        let states = spec.states_at(&times).unwrap();
        let osc: Vec<f64> = states
            .iter()
            .map(|s| mean_semi_major_axis_m(CentralBody::Earth, spec.epoch, s, false).unwrap())
            .collect();
        let mean: Vec<f64> = states
            .iter()
            .map(|s| mean_semi_major_axis_m(CentralBody::Earth, spec.epoch, s, true).unwrap())
            .collect();
        let spread = |v: &[f64]| {
            v.iter().copied().fold(f64::MIN, f64::max) - v.iter().copied().fold(f64::MAX, f64::min)
        };
        assert!(spread(&osc) > 15_000.0, "{}", spread(&osc));
        assert!(spread(&mean) < 100.0, "{}", spread(&mean));
        // 逆向き: 平均要素から作った接触の状態の平均の長半径は元の値
        let el = spec.kepler_elements().unwrap();
        let x = osculating_state_from_mean(CentralBody::Earth, spec.epoch, &el).unwrap();
        let back = mean_semi_major_axis_m(CentralBody::Earth, spec.epoch, &x, true).unwrap();
        assert!((back - a).abs() < 1e-3, "{back}");
        // 接触の離心率は J2 で周回の中で振れるが、周回平均は周回のどこから求めてもほぼ同じ（1e-5 以内）
        let forces = ForceConfig::gravity_only(GravityModel::J2);
        let e_at = |k: usize| {
            osculating_elements(&states[k], CentralBody::Earth.gm())
                .unwrap()
                .e
        };
        let avg = |k: usize| {
            let t = spec.epoch.plus_seconds(times[k]);
            orbit_averaged_elements(CentralBody::Earth, &forces, t, &states[k]).unwrap()
        };
        let osc: Vec<f64> = (0..states.len()).map(e_at).collect();
        assert!(spread(&osc) > 4e-4, "{}", spread(&osc));
        let (a10, a40) = (avg(10), avg(40));
        assert!((a10.e - a40.e).abs() < 1e-5, "{} vs {}", a10.e, a40.e);
        assert!((a10.a_m - mean[10]).abs() < 1e-6);
    }

    /// 月の赤道面の円軌道では J2 の短周期項が 0 なので、平均の長半径は接触の長半径に等しい。
    /// 項を ECI の z 軸基準で評価すると、月の自転軸との 22° のずれで傾斜角 22° の軌道として −70 m ほどずれる。
    #[test]
    fn lunar_equatorial_circular_orbit_has_no_short_period_term() {
        let moon = CentralBody::Moon;
        let epoch = Epoch::parse("2027-04-01T00:00:00Z").unwrap();
        let a = moon.radius_m() + 100e3;
        let v = (moon.gm() / a).sqrt();
        let back = equatorial_frame(moon, epoch).transpose();
        let state = OrbitState {
            r_eci: back.mul_vec(Vec3::new(a, 0.0, 0.0)),
            v_eci: back.mul_vec(Vec3::new(0.0, v, 0.0)),
        };
        let mean = mean_semi_major_axis_m(moon, epoch, &state, true).unwrap();
        assert!((mean - a).abs() < 1.0, "{} m", mean - a);
    }
}
