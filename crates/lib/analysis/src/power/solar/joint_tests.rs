//! 関節で動く太陽電池の検証。手計算（法線の回転・角度の保持・範囲・名目の入射）と、ナディア指向の円軌道で
//! 軌道面の法線に回転軸を置いたパドルの発電の式（下の導出）。

use super::*;
use crate::power::orbit_generation::{
    OrbitGeneration, OrbitGenerationInput, OrbitGenerationJointLimit,
};
use crate::power::solar_sunlit::{SolarSunlit, SolarSunlitCase, SolarSunlitInput, SolarSunlitSun};
use crate::power::testkit::{leo_timeline, nadir_pointing_z};
use crate::spec::{Analysis, Verdict, is_sunlit, masked_time_mean};
use sat_astro::constants::R_EARTH;
use sat_astro::timeline;
use sat_units::typed::Angle;

const FLUX: f64 = 1361.0;
const AREA: f64 = 1.0;
const EFFICIENCY: f64 = 0.3;
/// 垂直入射・BOL のパネル 1 枚の発電 [W]（変換効率 1）。
const NORMAL_POWER: f64 = FLUX * AREA * EFFICIENCY;

fn panel(id: &str, normal: Vec3) -> SolarPanel {
    SolarPanel {
        id: id.to_owned(),
        area: Qty::from_raw(AREA),
        cell_efficiency: Fraction::new(EFFICIENCY),
        packing_factor: Some(Fraction::new(1.0)),
        eol_factor: Some(Fraction::new(0.8)),
        normal,
    }
}

fn angle(rad: f64) -> Qty<Angle> {
    Qty::from_raw(rad)
}

fn deg(d: f64) -> f64 {
    d.to_radians()
}

fn tracking(axis: Vec3, track: Vec3, panels: &[&str]) -> SolarJoint {
    SolarJoint {
        id: "DRIVE".to_owned(),
        parent: None,
        axis,
        law: SolarJointLaw::SunTracking { track },
        range: None,
        max_rate: None,
        panels: panels.iter().map(|p| (*p).to_owned()).collect(),
        motion: None,
    }
}

fn array(panels: Vec<SolarPanel>, joints: Vec<SolarJoint>) -> SolarArray {
    SolarArray {
        albedo: None,
        panels,
        solar_flux: Some(Qty::from_raw(FLUX)),
        conversion_efficiency: None,
        shadowing: None,
        joints,
    }
}

fn sun(azimuth_deg: f64, elevation_deg: f64) -> Vec3 {
    Vec3::from_spherical(deg(azimuth_deg), deg(elevation_deg))
}

fn power_of(a: &SolarArray, sun_dir: Vec3) -> f64 {
    a.panel_powers(sun_dir, 1.0, Qty::from_raw(FLUX), SolarLife::Bol)[0].value()
}

/// 手計算: 軸 z・track と法線 x。太陽が xy 面で 30° のとき、動いた法線は太陽に重なり、発電は垂直入射の
/// Φ·A·η = 1361 × 1 × 0.3 = 408.3 W。同じパネルを動かさなければ cos 30° 倍の 353.6 W。
#[test]
fn tracking_panel_faces_the_sun() {
    let s = sun(30.0, 0.0);
    let moved = array(
        vec![panel("P", Vec3::X)],
        vec![tracking(Vec3::Z, Vec3::X, &["P"])],
    );
    moved.validate().unwrap();
    assert!((power_of(&moved, s) - NORMAL_POWER).abs() < 1e-9);
    let fixed = array(vec![panel("P", Vec3::X)], vec![]);
    assert!((power_of(&fixed, s) - NORMAL_POWER * deg(30.0).cos()).abs() < 1e-9);
}

/// 手計算: 太陽が回転面から 20° 外れていると、追尾しても残る入射角は 20° で、発電は cos 20° 倍。
#[test]
fn out_of_plane_sun_leaves_the_elevation_as_the_incidence_angle() {
    let s = sun(30.0, 20.0);
    let a = array(
        vec![panel("P", Vec3::X)],
        vec![tracking(Vec3::Z, Vec3::X, &["P"])],
    );
    assert!((power_of(&a, s) - NORMAL_POWER * deg(20.0).cos()).abs() < 1e-9);
    let mut state = a.joint_state();
    a.advance_joints(&mut state, 0.0, s);
    assert!((state.angles()[0] - deg(30.0)).abs() < 1e-12);
    let n = a.panel_normals(&state)[0];
    assert!((n.angle_to(s) - deg(20.0)).abs() < 1e-9);
}

/// 関節の無いパネルは動かず、関節で動くパネルだけが動く（同じ軸でも、法線が違えば違う向きに動く）。
#[test]
fn only_the_panels_of_the_joint_move() {
    let a = array(
        vec![panel("MOVES", Vec3::X), panel("STAYS", Vec3::Y)],
        vec![tracking(Vec3::Z, Vec3::X, &["MOVES"])],
    );
    let mut state = a.joint_state();
    a.advance_joints(&mut state, 0.0, sun(90.0, 0.0));
    let normals = a.panel_normals(&state);
    assert!((normals[0] - Vec3::Y).norm() < 1e-12, "{:?}", normals[0]);
    assert_eq!(normals[1], Vec3::Y);
}

/// 太陽が軸の方向にあって角度が決まらないときは、1 つ前のサンプルの角度を保つ（最初のサンプルは 0）。
#[test]
fn angle_is_held_while_the_sun_is_along_the_axis() {
    let a = array(
        vec![panel("P", Vec3::X)],
        vec![tracking(Vec3::Z, Vec3::X, &["P"])],
    );
    let mut state = a.joint_state();
    a.advance_joints(&mut state, 0.0, Vec3::Z);
    assert_eq!(state.angles()[0], 0.0);
    a.advance_joints(&mut state, 0.0, sun(40.0, 10.0));
    assert!((state.angles()[0] - deg(40.0)).abs() < 1e-12);
    a.advance_joints(&mut state, 0.0, -Vec3::Z);
    assert!((state.angles()[0] - deg(40.0)).abs() < 1e-12);
}

/// 範囲がある関節は、範囲の中で理想に最も近い角度まで（折り返して近いほう）。理想 170°・範囲 ±90° は 90°、
/// 最初の角度は 0 を範囲に収めたもの（範囲 [20°, 80°] なら 20°）。
#[test]
fn travel_limits_hold_the_angle() {
    let mut j = tracking(Vec3::Z, Vec3::X, &["P"]);
    j.range = Some(SolarJointRange {
        min: angle(deg(-90.0)),
        max: angle(deg(90.0)),
    });
    let a = array(vec![panel("P", Vec3::X)], vec![j.clone()]);
    a.validate().unwrap();
    let mut state = a.joint_state();
    a.advance_joints(&mut state, 0.0, sun(170.0, 0.0));
    assert!((state.angles()[0] - deg(90.0)).abs() < 1e-12);
    // 90° のときの発電は cos(170° − 90°) = cos 80°
    assert!((power_of(&a, sun(170.0, 0.0)) - NORMAL_POWER * deg(80.0).cos()).abs() < 1e-9);
    j.range = Some(SolarJointRange {
        min: angle(deg(20.0)),
        max: angle(deg(80.0)),
    });
    let a = array(vec![panel("P", Vec3::X)], vec![j]);
    assert!((a.joint_state().angles()[0] - deg(20.0)).abs() < 1e-12);
}

#[test]
fn fixed_joint_turns_the_panel_by_its_angle() {
    let joint = SolarJoint {
        id: "DRIVE".to_owned(),
        parent: None,
        axis: Vec3::Z,
        law: SolarJointLaw::Fixed {
            angle: angle(deg(60.0)),
        },
        range: None,
        max_rate: None,
        panels: vec!["P".to_owned()],
        motion: None,
    };
    let a = array(vec![panel("P", Vec3::X)], vec![joint]);
    // 法線は 60° 回って (cos 60°, sin 60°, 0)。太陽が x なら cos 60° = 0.5 倍
    assert!((power_of(&a, Vec3::X) - NORMAL_POWER * 0.5).abs() < 1e-9);
}

#[test]
fn invalid_joints_are_rejected() {
    let ok = tracking(Vec3::Z, Vec3::X, &["P"]);
    let with = |f: &dyn Fn(&mut SolarJoint)| {
        let mut j = ok.clone();
        f(&mut j);
        array(vec![panel("P", Vec3::X)], vec![j]).validate()
    };
    assert!(with(&|_| {}).is_ok());
    assert!(with(&|j| j.axis = Vec3::ZERO).is_err());
    assert!(with(&|j| j.law = SolarJointLaw::SunTracking { track: Vec3::ZERO }).is_err());
    assert!(
        with(&|j| {
            j.range = Some(SolarJointRange {
                min: angle(1.0),
                max: angle(1.0),
            });
        })
        .is_err()
    );
    assert!(with(&|j| j.panels = vec!["NOPE".to_owned()]).is_err());
    assert!(
        with(&|j| {
            j.law = SolarJointLaw::Fixed { angle: angle(2.0) };
            j.range = Some(SolarJointRange {
                min: angle(-1.0),
                max: angle(1.0),
            });
        })
        .is_err()
    );
    let two = array(
        vec![panel("P", Vec3::X)],
        vec![
            tracking(Vec3::Z, Vec3::X, &["P"]),
            SolarJoint {
                id: "OTHER".to_owned(),
                parent: None,
                ..tracking(Vec3::Y, Vec3::X, &["P"])
            },
        ],
    );
    assert!(two.validate().is_err());
}

// ---- 駆動の角速度の上限

fn limited(rate_deg_s: f64) -> SolarJoint {
    SolarJoint {
        max_rate: Some(Qty::from_raw(deg(rate_deg_s))),
        ..tracking(Vec3::Z, Vec3::X, &["P"])
    }
}

/// `(時刻 [s], 太陽の方位 [deg])` の順に進めた角度 [deg]。
fn angles_along(joint: SolarJoint, steps: &[(f64, f64)]) -> Vec<f64> {
    let a = array(vec![panel("P", Vec3::X)], vec![joint]);
    a.validate().unwrap();
    let mut state = a.joint_state();
    steps
        .iter()
        .map(|&(t, azimuth)| {
            a.advance_joints(&mut state, t, sun(azimuth, 0.0));
            state.angles()[0].to_degrees()
        })
        .collect()
}

fn assert_close(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-9, "{got:?} != {want:?}");
    }
}

/// 手計算（上限 1 deg/s）: 最初は 10° に追い付いた状態。太陽が 50° へ飛ぶと 10 s ごとに 10° ずつ進み、40 s 後に追い付く。
/// 刻みの長さが変わっても、進む角度は経過時間に比例する。
#[test]
fn a_rate_limited_joint_turns_by_the_rate_times_the_elapsed_time() {
    let steps = [
        (0.0, 10.0),
        (10.0, 50.0),
        (15.0, 50.0),
        (40.0, 50.0),
        (60.0, 50.0),
    ];
    assert_close(
        &angles_along(limited(1.0), &steps),
        &[10.0, 20.0, 25.0, 50.0, 50.0],
    );
}

/// 範囲の無い関節は ±180° をまたいで近いほうに回る（170° から −170° へは +20°）。
#[test]
fn an_unlimited_range_turns_the_short_way_across_half_a_turn() {
    let steps = [(0.0, 170.0), (5.0, -170.0), (15.0, -170.0), (20.0, -170.0)];
    assert_close(
        &angles_along(limited(1.0), &steps),
        &[170.0, 175.0, -175.0, -170.0],
    );
}

/// 範囲のある関節は範囲の外を通れない: ±175° の範囲で 170° から −170° へは、0° を通って 340° 戻る。
#[test]
fn a_joint_with_a_range_goes_back_through_its_range() {
    let joint = SolarJoint {
        range: Some(SolarJointRange {
            min: angle(deg(-175.0)),
            max: angle(deg(175.0)),
        }),
        ..limited(1.0)
    };
    let steps = [
        (0.0, 170.0),
        (170.0, -170.0),
        (339.0, -170.0),
        (340.0, -170.0),
    ];
    assert_close(&angles_along(joint, &steps), &[170.0, 0.0, -169.0, -170.0]);
}

/// 1 回転を超えて回れる関節（±270°）は、180° をまたいでもそのまま進む: 179° から太陽の −179° へは 181° へ 2° 回る。
/// 同じ向きの角度が範囲に無くなれば（280° → −80°）、範囲の中を戻る。
#[test]
fn a_range_wider_than_a_turn_goes_on_past_half_a_turn() {
    let joint = SolarJoint {
        range: Some(SolarJointRange {
            min: angle(deg(-270.0)),
            max: angle(deg(270.0)),
        }),
        ..limited(1.0)
    };
    let steps = [
        (0.0, 179.0),
        (1.0, -179.0),
        (2.0, -179.0),
        (90.0, -91.0),
        (190.0, -80.0),
    ];
    assert_close(
        &angles_along(joint, &steps),
        &[179.0, 180.0, 181.0, 269.0, 169.0],
    );
}

/// 上限が太陽の動きより速ければ、上限の無い関節と同じ角度（ビットまで）。
#[test]
fn a_fast_enough_rate_changes_nothing() {
    let steps: Vec<_> = (0..80)
        .map(|k| (f64::from(k) * 10.0, f64::from(k) * 7.0))
        .collect();
    let free = angles_along(tracking(Vec3::Z, Vec3::X, &["P"]), &steps);
    assert_eq!(angles_along(limited(1.0), &steps), free);
}

/// 熱の外部入熱とセンサの視野が使う連鎖（`JointChain`）は、同じ上限と時刻で電源と同じ角度になる。
#[test]
fn the_joint_chain_follows_the_same_limited_angle() {
    use crate::joint::{JointChain, ThermalJoint};
    let solar = limited(1.0);
    let chain = JointChain::new(
        "Thermal",
        &[ThermalJoint {
            id: solar.id.clone(),
            parent: None,
            pivot: Vec3::ZERO,
            axis: solar.axis,
            law: solar.law.clone(),
            range: None,
            max_rate: solar.max_rate,
            parts: vec!["P".to_owned()],
        }],
        std::iter::once("P"),
    )
    .unwrap();
    let steps = [(0.0, 10.0), (10.0, 120.0), (13.0, 170.0), (200.0, -170.0)];
    let mut poses = Vec::new();
    let chained: Vec<f64> = steps
        .iter()
        .map(|&(t, azimuth)| {
            poses = chain.at(t, sun(azimuth, 0.0), &poses);
            poses[0].angle.to_degrees()
        })
        .collect();
    assert_close(&chained, &[10.0, 20.0, 23.0, -170.0]);
    assert_eq!(chained, angles_along(solar, &steps));
}

#[test]
fn a_rate_must_be_positive_and_finite() {
    for rate in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(
            array(vec![panel("P", Vec3::X)], vec![limited(rate)])
                .validate()
                .is_err()
        );
    }
}

// ---- ナディア指向の円軌道（軌道面の法線に回転軸を置いたパドル）

/// ナディア指向（+Z が地心、+X が速度方向）では、機体の y 軸は軌道面の法線（−ĥ）で、機体座標の太陽方向の y 成分は
/// 軌道の 1 周のあいだ一定で ŝ·ŷ = −sin β（β: 太陽と軌道面のなす角）。残りの成分が軌道面の中で 1 周に 1 回転する。
///
/// パドルの回転軸を y、追尾する向きと法線を天頂（−Z）とすると、追尾したパネルの法線は太陽の軌道面の中の成分に重なる。
/// 残る入射角は軌道面からの外れの β そのもので、**日照中のすべてのサンプルで cos(入射) = cos β**
/// （β = 0 なら 1。発電 = Φ·A·η·cos β）。同じパネルを天頂向きに固定すると、太陽が軌道面の中（β = 0）のとき、
/// 地心から見た太陽の方向と天頂のなす角 ψ で cos(入射) = max(0, cos ψ)。円柱影の日陰は ψ = π を中心に半幅 ε = asin(R/r)
/// なので、日照は |ψ| < π − ε、この中で max(0, cos ψ) の積分は ∫_{−π/2}^{π/2} cos ψ dψ = 2。
/// 日照中の平均は 2 / (2(π − ε)) = 1 / (π − ε)。
fn orbit_input(beta_deg: f64, tracked: bool) -> OrbitGenerationInput {
    let zenith = -Vec3::Z;
    let joints = if tracked {
        vec![tracking(Vec3::Y, zenith, &["P"])]
    } else {
        vec![]
    };
    let mut timeline = leo_timeline(nadir_pointing_z(), 2.0, 10.0);
    timeline.sampling.beta = Some(Qty::from_raw(deg(beta_deg)));
    OrbitGenerationInput {
        joint_limits: Vec::new(),
        timeline,
        array: array(vec![panel("P", zenith)], joints),
        life: Some(SolarLife::Bol),
    }
}

/// 日照中のサンプル（時刻・太陽方向（機体座標））。
fn sunlit_samples(input: &OrbitGenerationInput) -> Vec<(f64, Vec3)> {
    timeline::build(&input.timeline)
        .unwrap()
        .iter()
        .filter(|s| is_sunlit(s))
        .map(|s| (s.t_s, s.sun_dir_body()))
        .collect()
}

/// 日照中の |β|（太陽方向の機体 y 成分から。最大）。
fn max_beta(input: &OrbitGenerationInput) -> f64 {
    sunlit_samples(input)
        .iter()
        .map(|(_, s)| s.dot(Vec3::Y).abs().asin())
        .fold(0.0, f64::max)
}

#[test]
fn tracked_paddle_at_zero_beta_gives_normal_incidence() {
    let input = orbit_input(0.0, true);
    let out = OrbitGeneration::run(&input).unwrap();
    // 日照中の β は 0 の近く（RAAN の歳差と太陽の見かけの動きがほぼ打ち消す）。そのずれ β_max での cos β_max が下限
    let beta_max = max_beta(&input);
    assert!(beta_max < deg(0.1), "{}", beta_max.to_degrees());
    let lower = NORMAL_POWER * beta_max.cos();
    let got = out.sunlit_average.value();
    assert!(got <= NORMAL_POWER + 1e-9 && got >= lower - 1e-9, "{got}");
    // 追尾した角度は 1 周で一回りする（最小・最大は ±π の近く）
    let j = &out.joint_angles[0];
    assert_eq!(j.id, "DRIVE");
    assert!(j.max.value() > deg(170.0) && j.min.value() < deg(-170.0));
    assert_eq!(
        out.series
            .channels
            .iter()
            .filter(|c| c.key == "joint:DRIVE")
            .count(),
        1
    );
    assert!(out.checks.iter().any(|c| c.key == "joint_pose"));
}

#[test]
fn tracked_paddle_gives_cos_beta_per_sample() {
    for beta in [0.0, 30.0, -45.0] {
        let input = orbit_input(beta, true);
        let out = OrbitGeneration::run(&input).unwrap();
        // サンプルごとの式: cos(入射) = √(1 − (ŝ·ŷ)²)（追尾後に残るのは軸方向の成分だけ）を、日照中の時間平均（台形則）にする
        let samples = timeline::build(&input.timeline).unwrap();
        let t: Vec<f64> = samples.iter().map(|s| s.t_s).collect();
        let lit: Vec<bool> = samples.iter().map(is_sunlit).collect();
        let p: Vec<f64> = samples
            .iter()
            .map(|s| NORMAL_POWER * (1.0 - s.sun_dir_body().dot(Vec3::Y).powi(2)).sqrt())
            .collect();
        let expect = masked_time_mean(&t, &p, &lit).unwrap();
        assert!(
            (out.sunlit_average.value() / expect - 1.0).abs() < 1e-9,
            "beta {beta}: {} vs {expect}",
            out.sunlit_average.value()
        );
        // 手計算: 日照中の平均は Φ·A·η·cos β。β はこの期間で少しずれるので、日照中の cos β の最小・最大の間にある
        let cos: Vec<f64> = sunlit_samples(&input)
            .iter()
            .map(|(_, s)| (1.0 - s.dot(Vec3::Y).powi(2)).sqrt())
            .collect();
        let lo = cos.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = cos.iter().copied().fold(0.0, f64::max);
        let got = out.sunlit_average.value();
        assert!(got >= NORMAL_POWER * lo - 1e-9 && got <= NORMAL_POWER * hi + 1e-9);
        assert!((lo - deg(beta).cos()).abs() < 2e-3 && (hi - deg(beta).cos()).abs() < 2e-3);
    }
}

#[test]
fn fixed_zenith_panel_gives_the_half_sine_average() {
    let input = orbit_input(0.0, false);
    let out = OrbitGeneration::run(&input).unwrap();
    let orbit = input.timeline.orbit().elements().unwrap().elements.clone();
    let eps = (R_EARTH / orbit.semi_major_axis.value()).asin();
    let expect = NORMAL_POWER / (std::f64::consts::PI - eps);
    // 誤差の見積もり: 日照の窓の端のサンプルの取り方で日照中のサンプル数 N が ±1 サンプルずつ変わりうる
    // （N は 1 周 568 サンプルのうちの 6 割ほど）ので 2/N。窓の外側は発電 0 なので分母だけが効く
    let n_lit = sunlit_samples(&input).len() as f64 / 2.0;
    let tolerance = expect * 2.0 / n_lit;
    let got = out.sunlit_average.value();
    assert!(
        (got - expect).abs() < tolerance,
        "{got} vs {expect} ± {tolerance}"
    );
    // 動かさないパネルは追尾より小さい（1/(π − ε) ≈ 0.51 倍）
    let tracked = OrbitGeneration::run(&orbit_input(0.0, true)).unwrap();
    assert!(got < 0.6 * tracked.sunlit_average.value());
    assert!(out.joint_angles.is_empty() && out.checks.iter().all(|c| c.key == "condition"));
}

/// `power.solar_sunlit` も動く法線で平均を出し、関節の角度の最小・最大と、法線と太陽のなす角（β = 0 で 0 の近く）を載せる。
#[test]
fn sunlit_analysis_reports_joint_angles() {
    let input = orbit_input(0.0, true);
    let case = SolarSunlitCase {
        id: "nadir".to_owned(),
        label: String::new(),
        sun: SolarSunlitSun::Timeline {
            timeline: Box::new(input.timeline.clone()),
        },
        joint_laws: JointLaws::new(),
    };
    let out = SolarSunlit::run(&SolarSunlitInput {
        array: input.array.clone(),
        cases: vec![case],
    })
    .unwrap();
    let r = &out.cases[0];
    assert!((r.bol.value() - NORMAL_POWER).abs() < NORMAL_POWER * 1e-3);
    assert!(r.panels[0].mean_sun_angle.value() < deg(0.1));
    assert_eq!(out.joint_angles[0].case, "nadir");
    let angles = &out.joint_angles[0].joint_angles[0];
    assert_eq!(angles.id, "DRIVE");
    assert!(angles.max.value() > angles.min.value());
    assert_eq!(out.checks[0].key, "joint_pose");
}

#[test]
fn a_shadow_box_may_only_be_listed_once() {
    let mut a = tracking(Vec3::Z, Vec3::X, &["P"]);
    let mut b = tracking(Vec3::Z, Vec3::X, &["Q"]);
    b.id = "SECOND".to_owned();
    let motion = |boxes: &[&str]| SolarJointMotion {
        pivot: Vec3::ZERO,
        boxes: boxes.iter().map(|id| (*id).to_owned()).collect(),
    };
    a.motion = Some(motion(&["BOX", "BOX"]));
    assert!(matches!(
        array(vec![panel("P", Vec3::X)], vec![a.clone()]).validate(),
        Err(AnalysisError::InvalidInput(_))
    ));
    a.motion = Some(motion(&["BOX"]));
    b.motion = Some(motion(&["BOX"]));
    assert!(matches!(
        array(vec![panel("P", Vec3::X), panel("Q", Vec3::X)], vec![a, b]).validate(),
        Err(AnalysisError::InvalidInput(_))
    ));
}

/// ケースの関節の則は、そのケースだけの則になる。0° に固定すると、則を書いた配列で回した結果と同じ値。
#[test]
fn a_sunlit_case_can_replace_the_joint_law() {
    let input = orbit_input(0.0, true);
    let case = |id: &str, joint_laws: JointLaws| SolarSunlitCase {
        id: id.to_owned(),
        label: String::new(),
        sun: SolarSunlitSun::Timeline {
            timeline: Box::new(input.timeline.clone()),
        },
        joint_laws,
    };
    let zero = SolarJointLaw::Fixed {
        angle: Qty::from_raw(0.0),
    };
    let laws = JointLaws::from([("DRIVE".to_owned(), zero.clone())]);
    let run = |array: &SolarArray, cases| {
        SolarSunlit::run(&SolarSunlitInput {
            array: array.clone(),
            cases,
        })
        .unwrap()
    };
    let out = run(
        &input.array,
        vec![case("track", JointLaws::new()), case("held", laws)],
    );
    let mut written = input.array.clone();
    written.joints[0].law = zero;
    let held = run(&written, vec![case("held", JointLaws::new())]);
    assert!((out.cases[0].bol.value() - NORMAL_POWER).abs() < NORMAL_POWER * 1e-3);
    assert_eq!(out.cases[1].bol.value(), held.cases[0].bol.value());
    assert!(out.cases[1].bol.value() < 0.6 * out.cases[0].bol.value());
    assert_eq!(out.joint_angles[1].joint_angles[0].max.value(), 0.0);
}

/// 範囲 ±90° のパドルは、太陽が裏へ回ると反対側の端へ 180° 戻る。上限が無ければ瞬時に戻り、遅い駆動では遅れて、
/// 発電が減る。減少の割合と軌道平均は互いに合う。上限を書かない入力には欄が無い。
#[test]
fn orbit_generation_reports_the_lag_and_the_loss_of_a_rate_limit() {
    let run = |rate_deg_s: Option<f64>| {
        let mut input = orbit_input(0.0, true);
        input.array.joints[0].range = Some(SolarJointRange {
            min: angle(deg(-90.0)),
            max: angle(deg(90.0)),
        });
        input.array.joints[0].max_rate = rate_deg_s.map(|r| Qty::from_raw(deg(r)));
        OrbitGeneration::run(&input).unwrap()
    };
    let free = run(None);
    assert!(free.joint_rate.is_none());
    // 軌道の角速度（約 0.06 deg/s）より速く、裏側の半周で戻り切れる
    let quick = run(Some(100.0));
    let report = quick.joint_rate.unwrap();
    assert_eq!(report.by_joint[0].lagging_fraction.value(), 0.0);
    assert_eq!(report.orbit_average_loss.value(), 0.0);
    assert_eq!(quick.orbit_average.value(), free.orbit_average.value());
    // 軌道の角速度より遅い
    let slow = run(Some(0.03));
    let report = slow.joint_rate.unwrap();
    let lag = &report.by_joint[0];
    assert_eq!(lag.id, "DRIVE");
    let fraction = lag.lagging_fraction.value();
    assert!(fraction > 0.5 && fraction <= 1.0, "{fraction}");
    assert!(lag.max_lag.value() > deg(30.0));
    let ideal = report.unlimited_orbit_average.value();
    assert_eq!(ideal, free.orbit_average.value());
    let loss = report.orbit_average_loss.value();
    assert!(loss > 0.0 && (ideal - loss - slow.orbit_average.value()).abs() < 1e-9);
    assert!((report.loss_fraction.value() - loss / ideal).abs() < 1e-12);
}

/// 角度と角速度への要求の判定: 範囲 ±90°・上限 0.03 deg/s の関節は、角度の要求 ±90° を満たし、使う範囲より狭い ±4° は破る。
/// 角速度は、上限のある関節では要求が上限と同じなら満たし、下回れば破る。要求の無い入力には判定が無い。
#[test]
fn orbit_generation_judges_the_angle_and_rate_requirements() {
    let run = |id: &str, angle_deg: f64, rate_deg_s: f64| {
        let mut input = orbit_input(0.0, true);
        input.array.joints[0].range = Some(SolarJointRange {
            min: angle(deg(-90.0)),
            max: angle(deg(90.0)),
        });
        input.array.joints[0].max_rate = Some(Qty::from_raw(deg(0.03)));
        input.joint_limits = vec![OrbitGenerationJointLimit {
            id: id.to_owned(),
            min_angle: Some(angle(deg(-angle_deg))),
            max_angle: Some(angle(deg(angle_deg))),
            max_rate: Some(Qty::from_raw(deg(rate_deg_s))),
        }];
        OrbitGeneration::run(&input)
    };
    let verdicts = |angle_deg, rate| {
        let out = run("DRIVE", angle_deg, rate).unwrap();
        ["joint_angle_min", "joint_angle_max", "joint_rate_max"].map(|k| {
            let key = format!("{k}:DRIVE");
            out.checks.iter().find(|c| c.key == key).unwrap().verdict
        })
    };
    assert_eq!(verdicts(90.0, 0.03), [Verdict::Ok; 3]);
    assert_eq!(verdicts(4.0, 0.029), [Verdict::Violation; 3]);
    assert!(run("OTHER", 90.0, 1.0).is_err());
    let free = OrbitGeneration::run(&orbit_input(0.0, true)).unwrap();
    assert!(free.checks.iter().all(|c| !c.key.starts_with("joint_rate")));
    // 範囲の無い関節が ±180° をまたいでも、角速度は軌道の角速度（1 周で 360°）のまま
    let peak = free.joint_angles[0].peak_rate.unwrap().value();
    let orbital = std::f64::consts::TAU / free.period.value();
    assert!((peak / orbital - 1.0).abs() < 0.01, "{peak} vs {orbital}");
}

/// 2 軸の追尾: y 軸の関節の先に z 軸の関節。どちらも +X を太陽へ向けるので、どの太陽方向でも面が太陽に正対する。
/// 1 軸だけなら、軸に平行な成分の分だけ外れる（`cos` は軸に垂直な成分の長さ）。
#[test]
fn two_chained_joints_point_the_panel_straight_at_the_sun() {
    let mut inner = tracking(Vec3::Y, Vec3::X, &[]);
    inner.id = "INNER".to_owned();
    let mut outer = tracking(Vec3::Z, Vec3::X, &["P"]);
    outer.id = "OUTER".to_owned();
    outer.parent = Some("INNER".to_owned());
    let both = array(vec![panel("P", Vec3::X)], vec![inner.clone(), outer]);
    both.validate_joints().unwrap();
    inner.panels = vec!["P".to_owned()];
    let one = array(vec![panel("P", Vec3::X)], vec![inner]);
    for (azimuth, elevation) in [(20.0, 35.0), (110.0, -50.0), (-160.0, 5.0)] {
        let s = sun(azimuth, elevation);
        let facing = |a: &SolarArray| {
            let mut state = a.joint_state();
            a.advance_joints(&mut state, 0.0, s);
            a.panel_normals(&state)[0].dot(s)
        };
        assert!((facing(&both) - 1.0).abs() < 1e-12);
        assert!((facing(&one) - s.x.hypot(s.z)).abs() < 1e-12);
    }
}

/// 連鎖の親は子より前に要り、影の幾何は連鎖でそろっていなければならない。
#[test]
fn a_chain_needs_its_parent_first_and_a_consistent_shadow_motion() {
    let mut inner = tracking(Vec3::Y, Vec3::X, &[]);
    inner.id = "INNER".to_owned();
    let mut outer = tracking(Vec3::Z, Vec3::X, &["P"]);
    outer.id = "OUTER".to_owned();
    outer.parent = Some("INNER".to_owned());
    let with = |joints| array(vec![panel("P", Vec3::X)], joints).validate_joints();
    assert!(with(vec![inner.clone(), outer.clone()]).is_ok());
    assert!(with(vec![outer.clone(), inner.clone()]).is_err());
    assert!(with(vec![outer.clone()]).is_err());
    outer.motion = Some(SolarJointMotion {
        pivot: Vec3::ZERO,
        boxes: Vec::new(),
    });
    assert!(with(vec![inner, outer]).is_err());
}
