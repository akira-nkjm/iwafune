//! 推力を入れた数値伝播（Cowell 法に推力の項と質量を足す）。[`crate::force`] の加速度と
//! [`crate::force::thrust`] の推力を [`crate::ode::Dop853`] で積分する。
//!
//! - 状態は位置・速度・質量・積んだ ΔV の 8 成分。質量は推薬の流量 `F / v_e`（[`crate::rocket::mass_flow_kg_s`]）で減る。
//! - 噴射の有無と面外の向きの符号は、制御の刻み（`control_step_s`）の始めに決めて刻みの間は保つ（sample-and-hold。
//!   刻みの中の微分は滑らかなので適応刻みが崩れない）。日照の判定は刻みの始めの円錐影（[`crate::shadow`]）。
//! - デューティ `d` は「噴いた時間 ≤ d × 噴いてよかった時間」になるように刻みごとに噴くかを決める。
//! - 目標は平均の長半径（[`super::mean_semi_major_axis_m`]。重力が点質量でなければ J2 の短周期項を引く）と傾斜角（接触）。
//!   ΔV の大きい方（長半径の変化 `|v₀ − v₁|` と面の変化 `v₀ π |Δi| / 2`）が目標を越えた刻みの中を線形に按分し、
//!   その長さで積分し直して終える。赤道面が目標なら、面法線の 1 刻みの変化を到達の分解能とする。上限までに届かなければ `reached = false`。

use super::mean::mean_semi_major_axis_m;
use super::numerical::NUMERICAL_INTEGRATOR;
use super::{OrbitState, mean_motion_rad_s, osculating_elements};
use crate::AstroError;
use crate::ephem::{Body, CentralBody};
use crate::force::thrust::{
    ThrustSteering, cos_argument_of_latitude, edelbaum_initial_yaw_rad, edelbaum_yaw_rad,
    tangential_direction, thrust_acceleration_eci,
};
use crate::force::{ForceConfig, GravityModel, acceleration_eci_about, validate_about};
use crate::math::Vec3;
use crate::math::bisect;
use crate::rocket::mass_flow_kg_s;
use crate::shadow::{ShadowModel, central_shadow_factor};
use crate::time::Epoch;
use core::f64::consts::{FRAC_PI_2, TAU};
use goal::Goal;

mod goal;

/// 噴射の仕方。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThrustArc {
    /// 推力 [N]
    pub thrust_n: f64,
    /// 有効排気速度 [m/s]
    pub exhaust_velocity_m_s: f64,
    pub steering: ThrustSteering,
    /// 噴射してよい日照率の下限（`None` なら日陰でも噴く）
    pub min_sunlit_factor: Option<f64>,
    /// デューティ（噴いてよい時間のうち噴く割合、0 < d ≤ 1）
    pub duty: f64,
    /// 制御の刻み [s]
    pub control_step_s: f64,
    /// 伝播の上限の時間 [s]
    pub max_duration_s: f64,
}

/// 目標の軌道（平均の長半径と傾斜角）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoweredTarget {
    pub semi_major_axis_m: f64,
    pub inclination_rad: f64,
}

/// 時系列の 1 点（ほぼ 1 周ごと）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoweredSample {
    /// 噴射の始めからの時間 [s]
    pub t_s: f64,
    pub state: OrbitState,
    /// 平均の長半径 [m]
    pub mean_semi_major_axis_m: f64,
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub mass_kg: f64,
    /// 積んだ ΔV [m/s]
    pub delta_v_m_s: f64,
    /// 前の点からの間に噴いた時間の割合
    pub firing_fraction: f64,
}

/// 推力を入れた伝播の結果。
#[derive(Debug, Clone, PartialEq)]
pub struct PoweredArc {
    /// 始め・ほぼ 1 周ごと・終わりの点
    pub samples: Vec<PoweredSample>,
    pub end_state: OrbitState,
    /// 始めから終わりまでの時間 [s]
    pub duration_s: f64,
    /// 噴いた時間の合計 [s]
    pub firing_time_s: f64,
    /// 積んだ ΔV [m/s]（`∫ F/m dt`）
    pub delta_v_m_s: f64,
    /// 使った推薬 [kg]
    pub propellant_kg: f64,
    pub end_mass_kg: f64,
    /// 目標に届いたか
    pub reached: bool,
}

type Y = [f64; 8];

fn pack(s: &OrbitState, mass: f64, dv: f64) -> Y {
    let (r, v) = (s.r_eci, s.v_eci);
    [r.x, r.y, r.z, v.x, v.y, v.z, mass, dv]
}

fn unpack(y: &Y) -> OrbitState {
    OrbitState {
        r_eci: Vec3::new(y[0], y[1], y[2]),
        v_eci: Vec3::new(y[3], y[4], y[5]),
    }
}

/// 刻みの間に保つ制御。
#[derive(Clone, Copy)]
struct Control {
    fire: bool,
    normal_sign: f64,
}

/// 伝播の文脈（変わらない値）。
struct Powered<'a> {
    central: CentralBody,
    forces: &'a ForceConfig,
    epoch: Epoch,
    arc: &'a ThrustArc,
    v0: f64,
    yaw0: f64,
    inertial_dir: Vec3,
    with_j2: bool,
}

impl Powered<'_> {
    fn step(&self, ctl: Control, t: f64, y: &Y, h: f64) -> Result<Y, AstroError> {
        if h <= 0.0 {
            return Ok(*y);
        }
        // 流量は一定なので、この刻みの終わりまでに質量が尽きるかは積分の前に決まる（尽きる直前は加速度が発散して
        // 積分器が「刻みが小さすぎる」で止まり、推薬が足りないことと区別できなくなる）。
        if ctl.fire
            && y[6] - mass_flow_kg_s(self.arc.thrust_n, self.arc.exhaust_velocity_m_s) * h <= 0.0
        {
            return Err(AstroError::PropellantExhausted);
        }
        let f = |s: f64, y: &Y| {
            let st = unpack(y);
            let g =
                acceleration_eci_about(self.central, self.forces, self.epoch.plus_seconds(s), &st);
            let (a, mdot, dv) = if ctl.fire {
                let dir = match self.arc.steering {
                    ThrustSteering::Tangential => {
                        let yaw = edelbaum_yaw_rad(self.v0, self.yaw0, y[7]);
                        tangential_direction(&st, yaw, ctl.normal_sign)
                    }
                    ThrustSteering::Inertial => self.inertial_dir,
                };
                let a = thrust_acceleration_eci(dir, self.arc.thrust_n, y[6]);
                let mdot = mass_flow_kg_s(self.arc.thrust_n, self.arc.exhaust_velocity_m_s);
                (a, mdot, a.norm())
            } else {
                (Vec3::ZERO, 0.0, 0.0)
            };
            let acc = g + a;
            [y[3], y[4], y[5], acc.x, acc.y, acc.z, -mdot, dv]
        };
        NUMERICAL_INTEGRATOR
            .integrate_at(f, t, *y, &[t + h])?
            .pop()
            .ok_or_else(|| {
                AstroError::InvalidInput("Propagation with thrust returned no result".into())
            })
    }

    fn value(&self, goal: Goal, y: &Y) -> Result<f64, AstroError> {
        let st = unpack(y);
        match goal {
            Goal::SemiMajorAxis(_) => {
                mean_semi_major_axis_m(self.central, self.epoch, &st, self.with_j2)
            }
            Goal::Inclination(_) => Ok(osculating_elements(&st, self.central.gm())?.i_rad),
        }
    }

    fn lit(&self, t: f64, y: &Y) -> bool {
        let Some(min) = self.arc.min_sunlit_factor else {
            return true;
        };
        let epoch = self.epoch.plus_seconds(t);
        let sun = self.central.relative_position_m(Body::Sun, epoch);
        central_shadow_factor(self.central, unpack(y).r_eci, sun, ShadowModel::Conical) >= min
    }

    fn sample(&self, t: f64, y: &Y, firing_fraction: f64) -> Result<PoweredSample, AstroError> {
        let state = unpack(y);
        let el = osculating_elements(&state, self.central.gm())?;
        Ok(PoweredSample {
            t_s: t,
            state,
            mean_semi_major_axis_m: mean_semi_major_axis_m(
                self.central,
                self.epoch,
                &state,
                self.with_j2,
            )?,
            eccentricity: el.e,
            inclination_rad: el.i_rad,
            mass_kg: y[6],
            delta_v_m_s: y[7],
            firing_fraction,
        })
    }
}

fn check(arc: &ThrustArc, mass0: f64) -> Result<(), AstroError> {
    let pos = |x: f64| x.is_finite() && x > 0.0;
    let ok = pos(arc.thrust_n)
        && pos(arc.exhaust_velocity_m_s)
        && pos(arc.control_step_s)
        && pos(arc.max_duration_s)
        && pos(mass0)
        && arc.duty > 0.0
        && arc.duty <= 1.0;
    if ok {
        Ok(())
    } else {
        Err(AstroError::InvalidInput(
            "Thrust, exhaust velocity, mass, control step and time limit must be positive, and duty must be greater than 0 and at most 1".into(),
        ))
    }
}

/// 中心天体 `central` のまわりを、元期 `epoch` の状態 `x0`・質量 `mass0` [kg] から、目標 `target` に着くまで噴射して伝播する。
pub fn propagate_powered(
    central: CentralBody,
    forces: &ForceConfig,
    epoch: Epoch,
    x0: OrbitState,
    mass0: f64,
    arc: &ThrustArc,
    target: &PoweredTarget,
) -> Result<PoweredArc, AstroError> {
    validate_about(central, forces)?;
    check(arc, mass0)?;
    let mu = central.gm();
    let with_j2 = forces.gravity != GravityModel::PointMass;
    let a0 = mean_semi_major_axis_m(central, epoch, &x0, with_j2)?;
    let i0 = osculating_elements(&x0, mu)?.i_rad;
    let (v0, v1) = ((mu / a0).sqrt(), (mu / target.semi_major_axis_m).sqrt());
    let di = target.inclination_rad - i0;
    let yaw0 = edelbaum_initial_yaw_rad(v0, v1, di)?;
    let along = x0.v_eci.normalized().unwrap_or(Vec3::X);
    let p = Powered {
        central,
        forces,
        epoch,
        arc,
        v0,
        yaw0,
        inertial_dir: along * yaw0.cos().signum(),
        with_j2,
    };
    let goal = if (v0 - v1).abs() >= v0 * FRAC_PI_2 * di.abs() {
        Goal::SemiMajorAxis(target.semi_major_axis_m)
    } else {
        Goal::Inclination(target.inclination_rad)
    };
    run(&p, goal, x0, mass0, di.signum())
}

/// 伝播の途中の値（状態・時刻・噴いた時間・時系列）。
struct Progress {
    y: Y,
    t: f64,
    /// `t` の足し算で丸めた分の合計（`t + t_err` が足した刻みの正確な和）。
    t_err: f64,
    fired: f64,
    eligible: f64,
    window_fired: f64,
    samples: Vec<PoweredSample>,
}

impl Progress {
    /// 時系列に今の点を足す（前の点からの噴いた割合と一緒に）。
    fn record(&mut self, p: &Powered<'_>) -> Result<(), AstroError> {
        let span = self.t - self.samples.last().map_or(0.0, |s| s.t_s);
        let frac = if span > 0.0 {
            self.window_fired / span
        } else {
            0.0
        };
        self.samples.push(p.sample(self.t, &self.y, frac)?);
        self.window_fired = 0.0;
        Ok(())
    }

    /// 刻みの始めに、噴くか（日照・デューティ）と面外の向きの符号を決める。
    fn control(&mut self, p: &Powered<'_>, di_sign: f64) -> Control {
        let dt = p.arc.control_step_s;
        let lit = p.lit(self.t, &self.y);
        if lit {
            self.eligible += dt;
        }
        // 累積の噴射時間はデューティ × 噴いてよい時間を超えない（丸め誤差の分だけ余裕を持たせる）。
        let fire = lit && self.fired + dt <= p.arc.duty * self.eligible * (1.0 + 1e-12);
        let normal_sign = cos_argument_of_latitude(&unpack(&self.y)).signum() * di_sign;
        Control { fire, normal_sign }
    }

    /// 長さ `h` だけ進んだ（噴いていれば噴いた時間に足す）。
    fn advance(&mut self, y: Y, h: f64, fire: bool) -> Result<(), AstroError> {
        self.y = y;
        // 足し算の丸め誤差を正確に取り出す（Knuth の TwoSum）。
        let t = self.t + h;
        let back = t - h;
        self.t_err += (self.t - back) + (h - (t - back));
        self.t = t;
        if fire {
            self.fired += h;
            self.window_fired += h;
        }
        if self.y[6] <= 0.0 {
            return Err(AstroError::PropellantExhausted);
        }
        Ok(())
    }
}

/// 刻みの終わりで非楕円（長半径が定義できない）になったときの、目標の値の代わり（どの有限の目標より大きい）。
const ESCAPED: f64 = f64::MAX;

/// 刻みの終わりが非楕円になった刻みで、目標の値に着く刻みの割合（0〜1）を二分法で求める。
/// 線形の按分は終わりの値が無いので使えない。途中で非楕円になる点は目標より大きいとみなす。
fn escape_fraction(
    p: &Powered<'_>,
    goal: Goal,
    ctl: Control,
    s: &Progress,
    h: f64,
    goal_value: f64,
) -> f64 {
    let gap = |w: f64| {
        p.step(ctl, s.t, &s.y, w * h)
            .and_then(|y| p.value(goal, &y))
            .map_or(ESCAPED, |v| v - goal_value)
    };
    // 終端の値が目標の許容幅（`at_goal`）に入るまで、時間割合の許容幅を縮めて探す。
    // 脱出の直前の目標は、時間に対して長半径が非常に速く変わるので、固定の幅では足りない。
    let mut tol = 1e-9;
    loop {
        let w = bisect(gap, 0.0, 1.0, tol, 200).unwrap_or(1.0);
        let end = p
            .step(ctl, s.t, &s.y, w * h)
            .and_then(|y| p.value(goal, &y));
        if at_goal(end, goal_value) || tol <= ESCAPE_MIN_TOL {
            return w;
        }
        tol *= 0.1;
    }
}

/// 二分法の時間割合の許容幅の下限（これ以上は倍精度で分解できない）。
const ESCAPE_MIN_TOL: f64 = 1e-16;

/// 非楕円の刻みで二分法が返した状態の値が、目標に着いているとみなせる相対の幅。
const ESCAPE_GOAL_TOL: f64 = 1e-6;

/// 二分法が返した状態の値 `value` が目標 `goal` に着いているか（非楕円の境界へ収束しただけの状態を、到達にしない）。
fn at_goal(value: Result<f64, AstroError>, goal: f64) -> bool {
    value.is_ok_and(|v| (v - goal).abs() <= ESCAPE_GOAL_TOL * goal.abs().max(1.0))
}

/// 経過時刻の丸め残差とみなす相対の大きさ（機械イプシロンの倍数。積分器が刻みを拒む `10 ε |t|` を超え、刻みと上限の
/// 時間を倍精度で表した誤差も覆う）。
const ELAPSED_ROUNDING: f64 = 16.0 * f64::EPSILON;

/// 上限の時間 `limit` までの残り `h` が、経過時刻 `t` の丸め残差か。`t_err` は `t` を足し重ねたときに丸めた分の合計。
///
/// 残差は上限の直前の端数にだけ現れる（制御の刻み `dt` より短い）。足した刻みの正確な和は `t + t_err` なので、正確な
/// 残り時間は `h - t_err`（符号つき。`t_err` が負なら見かけの残り `h` より実際は長い）で、これが表し方の誤差
/// （`ELAPSED_ROUNDING` × 時刻の大きさ）以下のときだけ残差とみなす。刻みの数から見積もると、正確に表せる最後の区間（整数秒を足した後の 0.5 s）も
/// 捨ててしまう。制御の刻みとの比で捨てると、刻みより遙かに短い有効な伝播を落とす。
fn is_rounding_residual(h: f64, dt: f64, t: f64, t_err: f64, limit: f64) -> bool {
    let tolerance = ELAPSED_ROUNDING * t.abs().max(limit.abs());
    // `h <= tolerance` は、積分器が拒む刻み（`10 ε |t|` 以下）を含む。`h - t_err` が許容幅を超えても、表し方の誤差以下の残りは積分できない。
    h < dt && (h - t_err <= tolerance || h <= tolerance)
}

/// 制御の刻みごとに進め、目標を越えた刻みで按分して終える。
fn run(
    p: &Powered<'_>,
    goal: Goal,
    x0: OrbitState,
    mass0: f64,
    di_sign: f64,
) -> Result<PoweredArc, AstroError> {
    let dt = p.arc.control_step_s;
    let goal_value = match goal {
        Goal::SemiMajorAxis(v) | Goal::Inclination(v) => v,
    };
    let y = pack(&x0, mass0, 0.0);
    let mut value = p.value(goal, &y)?;
    let rising = goal_value > value;
    let period = TAU / mean_motion_rad_s(p.central.gm(), x0.r_eci.norm());
    let every = ((period / dt).round() as usize).max(1);
    let max_steps = (p.arc.max_duration_s / dt).ceil() as usize;
    let first = p.sample(0.0, &y, 0.0)?;
    let mut s = Progress {
        y,
        t: 0.0,
        t_err: 0.0,
        fired: 0.0,
        eligible: 0.0,
        window_fired: 0.0,
        samples: vec![first],
    };
    let mut reached = (goal_value - value).abs() <= f64::EPSILON * goal_value.abs();
    let mut k = 0;
    while !reached && k < max_steps {
        // 最後の刻みは上限の時間で切る（刻みの整数倍でない上限を超えて積分しない）。
        let h = dt.min(p.arc.max_duration_s - s.t);
        if h <= 0.0 || is_rounding_residual(h, dt, s.t, s.t_err, p.arc.max_duration_s) {
            break;
        }
        let ctl = s.control(p, di_sign);
        let next = p.step(ctl, s.t, &s.y, h)?;
        // 長半径を上げる途中で 1 刻みのうちに脱出速度を超える（非楕円）と、目標は刻みの途中で越えている。
        let next_value = match p.value(goal, &next) {
            Ok(v) => v,
            Err(_) if rising && matches!(goal, Goal::SemiMajorAxis(_)) => ESCAPED,
            Err(e) => return Err(e),
        };
        let arrival = if next_value == ESCAPED {
            Some(escape_fraction(p, goal, ctl, &s, h, goal_value))
        } else {
            goal.arrival_fraction(unpack(&s.y), unpack(&next), value, next_value, rising)
        };
        if let Some(w) = arrival {
            let y = if w == 1.0 {
                next
            } else {
                p.step(ctl, s.t, &s.y, w * h)?
            };
            // 非楕円の刻みの按分は、二分法が非楕円の境界へ収束しただけのことがある（平均の長半径が目標を越えて戻る場合）。
            // 返す終端の値が目標に着いていなければ、到達にせず誤りにする。
            if next_value == ESCAPED && !at_goal(p.value(goal, &y), goal_value) {
                return Err(AstroError::InvalidInput(
                    "The orbit became non-elliptic before the target was reached".into(),
                ));
            }
            s.advance(y, w * h, ctl.fire)?;
            reached = true;
        } else {
            value = next_value;
            s.advance(next, h, ctl.fire)?;
        }
        k += 1;
        if reached || k % every == 0 {
            s.record(p)?;
        }
    }
    if s.samples.last().is_some_and(|x| x.t_s < s.t) {
        s.record(p)?;
    }
    Ok(PoweredArc {
        end_state: unpack(&s.y),
        duration_s: s.t,
        firing_time_s: s.fired,
        delta_v_m_s: s.y[7],
        propellant_kg: mass0 - s.y[6],
        end_mass_kg: s.y[6],
        reached,
        samples: s.samples,
    })
}

#[cfg(test)]
mod tests;
