//! 覆われた面・向き合う面が関節の姿勢に従うことのテスト（アルベド・惑星の赤外・宇宙への放射。定常の平均と非定常の右辺）。
//!
//! 共通の幾何（すべて手計算できる数）: 本体 `B` は 1 m 角の箱（面 +Z は z = 0.5、x, y ∈ [−0.5, 0.5]）。翼 `W` は厚さ 0.02 m の板
//! （x ∈ [0, 0.5]、y ∈ [−0.5, 0.5]、z ∈ [0.5, 0.52]）で、角度 0 では面 +Z の半分（x ∈ [0, 0.5]）に載って覆う → 開いている割合 0.5。
//! 関節 `J` は Y 軸まわり、支点 (0.5, 0, 0.5)（板の +x の縁）。右手系の +90° では板の点 (x, z) の支点からの差 (dx, dz) が
//! (dx cos + dz sin, −dx sin + dz cos) = (dz, −dx) になり、板は x ∈ [0.5, 0.52]、z ∈ [0.5, 1.0] に立つ（面の外。接触面の面積は 0）→ 開いている割合 1。

use super::*;
use crate::power::solar::{SolarJointLaw, SolarJointRange};
use crate::spec::{Analysis, ChannelKind, orbit_mean, orbit_ranges};
use crate::structure::external_geometry::ShadowingInput;
use crate::thermal::ThermalJoint;
use crate::thermal::network::{ThermalNetwork, ThermalSurface, tests::node};
use crate::thermal::orbit_heat::fixtures::leo_timeline;
use crate::thermal::orbit_heat::shading_tests::boxed;
use crate::thermal::range::ThermalMarginPolicy;
use crate::thermal::transient::{
    ThermalInitial, ThermalTransient, ThermalTransientInput, ThermalTransientOutput,
};
use sat_astro::attitude::AttitudeLaw;
use sat_astro::constants::{EARTH_IR, R_EARTH, SIGMA_SB};
use sat_units::typed::{Angle, Fraction};

/// 本体の外面 `B`（面積 0.1 m²、法線 +Z、ε = 0.8）の α。非定常の比較は放射だけを見るので 0 にできる。
fn network(joint: Option<(SolarJointLaw, Option<SolarJointRange>)>, alpha: f64) -> ThermalNetwork {
    let boxes = vec![
        boxed("B", [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        boxed("W", [0.25, 0.0, 0.51], [0.5, 1.0, 0.02]),
    ];
    ThermalNetwork {
        joints: joint
            .map(|(law, range)| ThermalJoint {
                id: "J".to_owned(),
                parent: None,
                pivot: Vec3::new(0.5, 0.0, 0.5),
                axis: Vec3::Y,
                law,
                range,
                max_rate: None,
                parts: vec!["W".to_owned()],
            })
            .into_iter()
            .collect(),
        plates: Vec::new(),
        mounts: None,
        nodes: vec![node("B", None)],
        conductive: vec![],
        radiative: vec![],
        enclosure: None,
        view_factors: None,
        surfaces: vec![ThermalSurface {
            id: "B".to_owned(),
            node: "B".to_owned(),
            area: Qty::from_raw(0.1),
            normal: Vec3::Z,
            count: 1,
            absorptivity: Some(alpha),
            emissivity: Some(0.8),
            coatings: vec![],
        }],
        shadowing: Some(ShadowingInput {
            boxes,
            enabled: None,
        }),
    }
}

fn fixed_angle(deg: f64) -> Option<(SolarJointLaw, Option<SolarJointRange>)> {
    Some((
        SolarJointLaw::Fixed {
            angle: Qty::<Angle>::from_raw(deg.to_radians()),
        },
        None,
    ))
}

fn tracking(range: Option<SolarJointRange>) -> Option<(SolarJointLaw, Option<SolarJointRange>)> {
    Some((SolarJointLaw::SunTracking { track: Vec3::Z }, range))
}

fn geometry(sun: Vec3) -> Geometry {
    Geometry {
        t_s: 0.0,
        sun_dir: sun,
        targets: sun.into(),
        sunlit: 1.0,
        solar_flux_w_m2: 1361.0,
        r_m: None,
    }
}

/// 地球が +Z 側（面 +Z の真上）にある高度 500 km、太陽は無い（日陰。惑星の赤外だけが入る）。
fn nadir_only() -> ThermalExposure {
    ThermalExposure::Fixed {
        sun_dir_body: None,
        nadir_body: Some(Vec3::Z),
        altitude: Qty::from_raw(500.0e3),
        central: CentralBody::Earth,
    }
}

/// 手計算: 面 +Z の開いている割合は、角度 0 で 1 − 0.5 = 0.5、+90° で 1。惑星の赤外の入熱 ε·IR·F·A·開いている割合
/// （F = (R/(R+h))²、A = 0.1 m²、ε = 0.8）と、宇宙への放射の係数 ε·σ·A·開いている割合は、その割合に比例する
/// （90° の値は 0° の値のちょうど 2 倍）。報告の覆われた割合と、覆う部品（書かれた姿勢と動かした姿勢の和）も確かめる。
#[test]
fn covered_fraction_follows_the_joint_angle() {
    let env = ThermalEnvironment::default();
    let f = (R_EARTH / (R_EARTH + 500.0e3)).powi(2);
    let ir_full = 0.8 * EARTH_IR * 0.1 * f;
    let space_full = 0.8 * SIGMA_SB * 0.1;

    let written = Compiled::new(&network(None, 0.9)).unwrap();
    let heat0 = exposure_heat(&written, &env, &nadir_only()).unwrap();
    assert!(
        (heat0.q[0] - 0.5 * ir_full).abs() < 1e-12 * ir_full,
        "{}",
        heat0.q[0]
    );
    assert!(heat0.space.is_none());
    assert!((written.space[0] - 0.5 * space_full).abs() < 1e-12 * space_full);

    let raised = Compiled::new(&network(fixed_angle(90.0), 0.9)).unwrap();
    let heat90 = exposure_heat(&raised, &env, &nadir_only()).unwrap();
    assert!(
        (heat90.q[0] - ir_full).abs() < 1e-12 * ir_full,
        "{}",
        heat90.q[0]
    );
    let space = heat90.space.as_ref().expect("the pose moved the wing");
    assert!(
        (space[0] - space_full).abs() < 1e-12 * space_full,
        "{}",
        space[0]
    );
    assert!((heat90.q[0] / heat0.q[0] - 2.0).abs() < 1e-12);
    // 書かれた姿勢の係数は変わらない（姿勢ごとの係数は別に持つ）
    assert!((raised.space[0] - 0.5 * space_full).abs() < 1e-12 * space_full);

    // 報告: 太陽がある向き（面 +Z は光を受けない横からの太陽）で測る。書かれた姿勢は半分が覆われ、+90° では覆われない
    let sunlit = |net: &Compiled| {
        let exposure = ThermalExposure::Fixed {
            sun_dir_body: Some(Vec3::X),
            nadir_body: Some(Vec3::Z),
            altitude: Qty::from_raw(500.0e3),
            central: CentralBody::Earth,
        };
        exposure_heat(net, &env, &exposure)
            .unwrap()
            .shadowing
            .unwrap()
            .parts
            .remove(0)
    };
    let part = sunlit(&written);
    assert!((part.covered.unwrap().value() - 0.5).abs() < 1e-12);
    assert!((part.exposed.unwrap().value() - 0.5).abs() < 1e-12);
    let part = sunlit(&raised);
    assert!(part.covered.unwrap().value().abs() < 1e-12);
    assert!((part.exposed.unwrap().value() - 1.0).abs() < 1e-12);
    assert_eq!(part.covered_by.unwrap(), vec!["W".to_owned()]);
}

/// 太陽追尾の関節: 太陽が +Z（板を追う向きの真上）なら角度 0（書かれた姿勢のまま。係数は `None`）、
/// 太陽が +X なら +90°（係数は 2 倍）。追尾の角度が決める姿勢の係数を、そのサンプルの姿勢で求める。
#[test]
fn tracking_pose_switches_the_emission_coefficient() {
    let net = Compiled::new(&network(tracking(None), 0.9)).unwrap();
    let env = ThermalEnvironment::default()
        .resolve(CentralBody::Earth)
        .unwrap();
    let full = 0.8 * SIGMA_SB * 0.1;
    let (_, at_z) = absorbed_posed(
        &net,
        &env,
        &geometry(Vec3::Z),
        &net.motion.at(0.0, Vec3::Z, &[]),
    );
    assert!(at_z.is_none());
    let (_, at_x) = absorbed_posed(
        &net,
        &env,
        &geometry(Vec3::X),
        &net.motion.at(0.0, Vec3::X, &[]),
    );
    assert!((at_x.unwrap()[0] - full).abs() < 1e-12 * full);
}

/// 軌道平均の定常解: 宇宙への放射の係数は、入熱と同じサンプルの係数の時間平均（`orbit_mean`）。ナディア指向では太陽の向きが
/// 1 周で回り、追尾の角度が変わる。係数は覆われた 0.5（角度 0）から開いた 1（板が立った姿勢）の間を動く。
#[test]
fn steady_coefficient_is_the_orbit_mean_of_the_sample_coefficients() {
    let net = Compiled::new(&network(tracking(None), 0.9)).unwrap();
    let mut timeline = leo_timeline(1.0, 30.0);
    timeline.sampling.span = Qty::from_raw(timeline.orbit().cycle().length_s());
    timeline.attitude = AttitudeLaw::NadirPointing {
        axis: Vec3::Z,
        along_track: Vec3::X,
        reference: None,
    };
    let env = ThermalEnvironment::default();
    let heat = mean_heat(&net, &env, &timeline).unwrap();
    let mean_space = heat.space.as_ref().expect("the pose moves").clone();

    let (t, geo) = timeline_geometry(&timeline).unwrap();
    let ranges = orbit_ranges(&t, timeline.orbit().cycle());
    let mut previous = Vec::new();
    let per_sample: Vec<f64> = geo
        .iter()
        .map(|g| {
            previous = net.motion.at(g.t_s, g.sun_dir, &previous);
            net.space_at(&previous).map_or(net.space[0], |s| s[0])
        })
        .collect();
    let expected = orbit_mean(&t, &per_sample, &ranges);
    assert!((mean_space[0] - expected).abs() < 1e-14 * expected);
    let (lo, hi) = per_sample
        .iter()
        .fold((f64::INFINITY, 0.0_f64), |(l, h), v| (l.min(*v), h.max(*v)));
    let full = 0.8 * SIGMA_SB * 0.1;
    assert!((lo - 0.5 * full).abs() < 1e-9 * full, "{lo}");
    assert!(hi > 0.99 * full && hi <= full * (1.0 + 1e-12), "{hi}");
    assert!(lo < mean_space[0] && mean_space[0] < hi);
}

fn cooling_input(
    joint: Option<(SolarJointLaw, Option<SolarJointRange>)>,
    span: f64,
) -> ThermalTransientInput {
    let mut timeline = leo_timeline(span, 60.0);
    timeline.attitude = AttitudeLaw::Inertial {
        q_body_to_eci: sat_astro::math::Quat::IDENTITY,
    };
    ThermalTransientInput {
        network: network(joint, 0.0),
        timeline,
        environment: ThermalEnvironment {
            albedo: Some(Fraction::new(0.0)),
            planet_ir: Some(Qty::from_raw(0.0)),
            ..ThermalEnvironment::default()
        },
        phases: vec![],
        heaters: vec![],
        initial: ThermalInitial::Uniform {
            temperature: Qty::from_raw(300.0),
        },
        max_step: None,
        rel_tol: Some(1e-11),
        abs_tol: Some(Qty::from_raw(1e-11)),
        margin: ThermalMarginPolicy::default(),
    }
}

/// 非定常: α = 0、アルベドと惑星の赤外 0 なら、節点は宇宙へ冷えるだけ: C dT/dt = −e·εσA (T⁴ − T_s⁴)（e は開いている割合）。
/// 時間を e 倍すれば同じ式なので、e = 1（追尾が板を +90° に立てる。可動範囲 [90°, 120°] が太陽の約 85° を 90° に収める）の T(t) は、
/// 書かれた姿勢（板が半分を覆う e = 0.5。関節なし）の T(2t) に等しい。右辺が書かれた姿勢の係数を使うと一致しない。
#[test]
fn transient_emission_follows_the_pose() {
    let range = Some(SolarJointRange {
        min: Qty::from_raw(90.0_f64.to_radians()),
        max: Qty::from_raw(120.0_f64.to_radians()),
    });
    let raised = ThermalTransient::run(&cooling_input(tracking(range), 600.0)).unwrap();
    let covered = ThermalTransient::run(&cooling_input(None, 1200.0)).unwrap();
    let a = &raised.series.channels[0].values;
    let c = &covered.series.channels[0].values;
    assert!(a[10] < 299.0, "it must cool: {}", a[10]);
    for k in 0..a.len() {
        assert!(
            (a[k] - c[2 * k]).abs() < 1e-6,
            "k={k}: {} vs {}",
            a[k],
            c[2 * k]
        );
    }
    // 同じ追尾でも、角度 0 の固定（板が覆ったまま）は書かれた姿勢と同じ冷え方
    let flat = ThermalTransient::run(&cooling_input(fixed_angle(0.0), 600.0)).unwrap();
    let flat_written = ThermalTransient::run(&cooling_input(None, 600.0)).unwrap();
    assert_eq!(
        flat.series.channels[0].values,
        flat_written.series.channels[0].values
    );
}

/// 関節が熱の影響のある箱を動かさないとき（板の部品 ID が箱に無い）は、姿勢が動いても関節なしとビット単位で同じ結果になる
/// （入熱・宇宙への放射の係数・報告・非定常の温度）。箱を動かさない姿勢（角度 0）は、動かした評価器を作らない元の経路のまま。
#[test]
fn a_joint_that_moves_no_box_changes_nothing() {
    let env = ThermalEnvironment::default();
    let plain = network(None, 0.9);
    let mut ghost = network(fixed_angle(37.0), 0.9);
    ghost.joints[0].parts = vec!["not-a-part".to_owned()];
    let sun = ThermalExposure::Fixed {
        sun_dir_body: Some(Vec3::new(1.0, 0.0, 1.0)),
        nadir_body: Some(Vec3::Z),
        altitude: Qty::from_raw(500.0e3),
        central: CentralBody::Earth,
    };
    let a = exposure_heat(&Compiled::new(&plain).unwrap(), &env, &sun).unwrap();
    let b_net = Compiled::new(&ghost).unwrap();
    let b = exposure_heat(&b_net, &env, &sun).unwrap();
    assert_eq!(a.q[0].to_bits(), b.q[0].to_bits());
    assert_eq!(
        b.space.as_ref().map_or(b_net.space[0], |s| s[0]).to_bits(),
        Compiled::new(&plain).unwrap().space[0].to_bits()
    );
    let (pa, pb) = (a.shadowing.unwrap().parts, b.shadowing.unwrap().parts);
    assert_eq!(
        pa[0].covered.unwrap().value().to_bits(),
        pb[0].covered.unwrap().value().to_bits()
    );
    assert_eq!(pa[0].mean.value().to_bits(), pb[0].mean.value().to_bits());

    let mut input = cooling_input(None, 600.0);
    input.network = network(None, 0.9);
    let mut moved = input.clone();
    moved.network = ghost;
    let (x, y) = (
        ThermalTransient::run(&input).unwrap(),
        ThermalTransient::run(&moved).unwrap(),
    );
    let bits = |o: &ThermalTransientOutput| -> Vec<u64> {
        o.series.channels[0]
            .values
            .iter()
            .map(|v| v.to_bits())
            .collect()
    };
    assert_eq!(bits(&x), bits(&y));
}

/// 出力の関節の角度は、入熱に使ったサンプルごとの角度（同じ `Motion::at` を順に進めた値と比べる）。`fixed` は書かれた角度のままで、
/// 関節が無ければ系列も無い。
#[test]
fn transient_reports_the_joint_angles_used_for_the_heat() {
    let angles = |joint| {
        let input = cooling_input(joint, 600.0);
        let out = ThermalTransient::run(&input).unwrap();
        let channel = out
            .series
            .channels
            .iter()
            .find(|c| c.kind == ChannelKind::JointAngle)
            .cloned();
        (input, out.series.t, channel)
    };
    let (input, t, channel) = angles(tracking(None));
    let channel = channel.expect("one joint");
    assert_eq!(channel.values.len(), t.len());
    let net = Compiled::new(&input.network).unwrap();
    let (_, geo) = timeline_geometry(&input.timeline).unwrap();
    let mut previous = Vec::new();
    for (g, angle) in geo.iter().zip(&channel.values) {
        previous = net.motion.at(g.t_s, g.sun_dir, &previous);
        assert!((previous[0].angle - angle).abs() < 1e-12);
    }
    assert_eq!(channel.key, format!("joint:{}", net_joint(&input)));
    assert_eq!(channel.subject.as_deref(), Some(net_joint(&input)));

    let (_, _, fixed) = angles(fixed_angle(30.0));
    let expected = 30_f64.to_radians();
    assert!(
        fixed
            .unwrap()
            .values
            .iter()
            .all(|a| (a - expected).abs() < 1e-12)
    );
    assert!(angles(None).2.is_none());
}

fn net_joint(input: &ThermalTransientInput) -> &str {
    &input.network.joints[0].id
}
