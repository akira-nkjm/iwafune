//! 太陽電池の発電の影（部品どうしの影）のテスト。影を数えた発電は、影なしの発電 × 面の日照割合（幾何は
//! `structure::external_geometry::tests::shading` で手計算している）。影を切る・影が無いときは、従来の値と厳密に等しい。

use super::*;
use crate::power::OrbitGeneration;
use crate::power::orbit_generation::OrbitGenerationInput;
use crate::power::testkit::{leo_timeline, sun_pointing_z};
use crate::spec::Analysis;
use crate::structure::interference::InterferenceBox;
use sat_astro::math::Quat;

const TOP: f64 = 0.005;

fn boxed(id: &str, c: [f64; 3], size: [f64; 3]) -> InterferenceBox {
    InterferenceBox {
        id: id.to_owned(),
        count: 1,
        position: Vec3::new(c[0], c[1], c[2]),
        orientation: Quat::IDENTITY,
        size: Vec3::new(size[0], size[1], size[2]),
        mount_ancestors: vec![],
    }
}

/// 1 m² のパネル "P"（面 +Z、板 1 m × 1 m × 10 mm の上面）。`others` は遮る箱。
fn array(others: Vec<InterferenceBox>, enabled: Option<bool>) -> SolarArray {
    let mut boxes = vec![boxed("P", [0.0, 0.0, 0.0], [1.0, 1.0, 0.01])];
    boxes.extend(others);
    SolarArray {
        albedo: None,
        panels: vec![SolarPanel {
            id: "P".to_owned(),
            area: Qty::from_raw(1.0),
            cell_efficiency: Fraction::new(0.3),
            packing_factor: Some(Fraction::new(1.0)),
            eol_factor: Some(Fraction::new(1.0)),
            normal: Vec3::Z,
        }],
        solar_flux: None,
        conversion_efficiency: None,
        shadowing: Some(ShadowingInput { boxes, enabled }),
        joints: Vec::new(),
    }
}

/// x ∈ [0, 0.5]（面の半分）の上、高さ 0.1〜0.2 にある箱。真上の光で日照割合 0.5。
fn half() -> InterferenceBox {
    boxed("A", [0.25, 0.0, TOP + 0.15], [0.5, 1.0, 0.1])
}

/// x ∈ [0.5, 1.5]（面の外）の、面から高さ 0.3〜0.4 の箱。+X 側 45° の光で日照割合 0.6。
fn side() -> InterferenceBox {
    boxed("S", [1.0, 0.0, TOP + 0.35], [1.0, 3.0, 0.1])
}

fn power(a: &SolarArray, sun: Vec3) -> f64 {
    let shading = a.shading();
    a.panel_powers_shaded(shading.as_ref(), sun, 1.0, a.flux(None), SolarLife::Bol)[0].value()
}

fn unshadowed(a: &SolarArray, sun: Vec3) -> f64 {
    a.panel_powers(sun, 1.0, a.flux(None), SolarLife::Bol)[0].value()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * b.abs().max(1.0)
}

/// 手計算: 1 m² × 30 % × 1361 W/m² = 408.3 W。真上で面の半分が影 → 204.15 W。45° の光は cos 45° = 1/√2 に日照割合 0.6 を掛ける。
#[test]
fn shaded_generation_is_the_unshadowed_generation_times_the_lit_fraction() {
    let a = array(vec![half()], None);
    assert!(close(unshadowed(&a, Vec3::Z), 408.3));
    assert!(close(power(&a, Vec3::Z), 204.15));
    let a = array(vec![side()], None);
    let oblique = Vec3::new(1.0, 0.0, 1.0);
    let expect = 408.3 * std::f64::consts::FRAC_1_SQRT_2 * 0.6;
    assert!(close(power(&a, oblique), expect));
    assert!(close(power(&a, Vec3::Z), 408.3));
}

#[test]
fn switched_off_or_without_shadows_the_numbers_are_the_old_ones_exactly() {
    let dirs = [Vec3::Z, Vec3::new(1.0, 0.0, 1.0), Vec3::new(0.2, -0.4, 1.0)];
    let off = array(vec![half(), side()], Some(false));
    assert!(off.shading().is_none());
    let mut none = array(vec![half(), side()], None);
    none.shadowing = None;
    // 影を落とす箱が無い（板だけ）なら、影ありの経路でも同じ（日照割合 1 を掛けるだけ）
    let alone = array(vec![], None);
    for d in dirs {
        assert_eq!(power(&off, d), unshadowed(&off, d));
        assert_eq!(power(&none, d), unshadowed(&none, d));
        assert_eq!(power(&alone, d), unshadowed(&alone, d));
    }
}

#[test]
fn a_cell_flush_on_its_panel_is_not_shadowed() {
    // セルは大きなパネルの上面に載る。パネルの上面はセルの面の裏にあり、遮らない
    let mut a = array(vec![], None);
    a.shadowing = Some(ShadowingInput {
        boxes: vec![
            boxed("P", [0.0, 0.0, 0.001], [0.3, 0.3, 0.002]),
            boxed("BACK", [0.0, 0.0, -0.01], [2.0, 2.0, 0.02]),
        ],
        enabled: None,
    });
    for d in [Vec3::Z, Vec3::new(1.0, 0.0, 1.0)] {
        assert_eq!(power(&a, d), unshadowed(&a, d));
    }
}

fn orbit_input(a: SolarArray) -> OrbitGenerationInput {
    OrbitGenerationInput {
        joint_limits: Vec::new(),
        timeline: leo_timeline(sun_pointing_z(), 2.0, 60.0),
        array: a,
        life: Some(SolarLife::Bol),
    }
}

/// 太陽指向（太陽は +Z で一定）の軌道: 日照中の平均発電は半分、日照割合の最小も平均も 0.5。
/// 影を切れば報告は無く、発電は影なしの値と厳密に等しい。
#[test]
fn orbit_generation_reports_the_lit_fractions_and_halves_the_generation() {
    let shaded = OrbitGeneration::run(&orbit_input(array(vec![half()], None))).unwrap();
    let mut plain_array = array(vec![half()], None);
    plain_array.shadowing = None;
    let plain = OrbitGeneration::run(&orbit_input(plain_array)).unwrap();
    assert!(close(
        shaded.sunlit_average.value(),
        0.5 * plain.sunlit_average.value()
    ));
    assert!(close(
        shaded.orbit_average.value(),
        0.5 * plain.orbit_average.value()
    ));
    let report = shaded.shadowing.expect("shadowing reported");
    assert_eq!(report.parts.len(), 1);
    let p = &report.parts[0];
    assert_eq!(p.id, "P");
    assert!(close(p.min.value(), 0.5) && close(p.mean.value(), 0.5) && p.samples > 0);
    assert!(plain.shadowing.is_none());
    let off = OrbitGeneration::run(&orbit_input(array(vec![half()], Some(false)))).unwrap();
    assert_eq!(off.orbit_average.value(), plain.orbit_average.value());
    assert!(off.shadowing.is_none());
}

/// 取付の子のセルが原点を通る +Y 軸のまわりを動きます。書かれた面は +X を向き、斜めの日射を受けます。
fn behind_body() -> SolarArray {
    let mut a = array(vec![boxed("BODY", [1.0, 0.0, -1.0], [0.6, 2.0, 0.6])], None);
    a.panels[0].normal = Vec3::X;
    let cell = &mut a.shadowing.as_mut().unwrap().boxes[0];
    cell.position = Vec3::new(0.0, 0.0, -2.0);
    cell.size = Vec3::new(0.01, 1.0, 0.2);
    cell.mount_ancestors.push("DRIVE".to_owned());
    a.joints.push(SolarJoint {
        id: "DRIVE".to_owned(),
        parent: None,
        axis: Vec3::Y,
        law: SolarJointLaw::SunTracking { track: Vec3::X },
        range: None,
        max_rate: None,
        panels: vec!["P".to_owned()],
        motion: Some(SolarJointMotion {
            pivot: Vec3::ZERO,
            boxes: vec!["P".to_owned()],
        }),
    });
    a
}

/// 斜めの日射 (1, 0, 1) に対し、書かれたセルの x−z は [1.905, 2.105]、手前の箱は [1.4, 2.6] の影を落とします。
/// −90° ではセルの面は +Z を向き、z ≈ 0 まで動くので、z ≤ −0.7 の本体はその面を遮りません。
#[test]
fn a_cell_behind_the_body_moves_out_of_full_shadow() {
    let mut a = behind_body();
    let sun = Vec3::X + Vec3::Z;
    a.joints[0].law = SolarJointLaw::Fixed { angle: Qty::ZERO };
    assert_eq!(power(&a, sun), 0.0);
    let fixed_zero = a.clone();
    a.joints.clear();
    assert_eq!(power(&a, sun).to_bits(), power(&fixed_zero, sun).to_bits());
    assert_eq!(
        serde_json::to_vec(
            &a.shading()
                .unwrap()
                .summary(&vec![(a.shading().unwrap().at(&a.joint_state()), sun)])
        )
        .unwrap(),
        serde_json::to_vec(&fixed_zero.shading().unwrap().summary(&vec![(
            fixed_zero.shading().unwrap().at(&fixed_zero.joint_state()),
            sun
        )]))
        .unwrap()
    );
    let mut a = fixed_zero;
    a.joints[0].law = SolarJointLaw::Fixed {
        angle: Qty::from_raw(-std::f64::consts::FRAC_PI_2),
    };
    assert!(power(&a, sun) > 0.0);
    assert_eq!(power(&a, sun), unshadowed(&a, sun));
}

/// 本体セルの面は 1 m 四方。動く板は光源側で +Y 軸まわりに回り、真上から見た影の幅は
/// 0.02|cos θ| + 0.5|sin θ| m、高さはセルと同じ 1 m です。
fn caster(angle: f64) -> SolarArray {
    let mut a = array(
        vec![boxed("PADDLE", [0.0, 0.0, 2.0], [0.02, 1.0, 0.5])],
        None,
    );
    a.joints.push(SolarJoint {
        id: "PADDLE".to_owned(),
        parent: None,
        axis: Vec3::Y,
        law: SolarJointLaw::Fixed {
            angle: Qty::from_raw(angle),
        },
        range: None,
        max_rate: None,
        panels: vec![],
        motion: Some(SolarJointMotion {
            pivot: Vec3::new(0.0, 0.0, 2.0),
            boxes: vec!["PADDLE".to_owned()],
        }),
    });
    a
}

#[test]
fn a_rotated_panel_casts_a_known_strip_on_the_body_cells() {
    for deg in [0.0_f64, 17.0, 90.0] {
        let angle = deg.to_radians();
        let a = caster(angle);
        let lit = 1.0 - (0.02 * angle.cos() + 0.5 * angle.sin());
        assert!(close(power(&a, Vec3::Z), lit * 408.3));
    }
}

/// 連鎖した関節: 根元の関節が板を z 軸まわりに 90° 回し、先の関節の軸（書かれた姿勢で x）を y 軸へ運ぶ。
/// 先で θ 回すと、1 つの関節が y 軸まわりに θ 回した板と同じ影になる。
#[test]
fn a_chained_caster_casts_the_same_strip_as_one_joint() {
    let angle = 17.0_f64.to_radians();
    let mut a = array(
        vec![boxed("PADDLE", [0.0, 0.0, 2.0], [1.0, 0.02, 0.5])],
        None,
    );
    let fixed = |id: &str, parent: Option<&str>, axis, angle, boxes: &[&str]| SolarJoint {
        id: id.to_owned(),
        parent: parent.map(str::to_owned),
        axis,
        law: SolarJointLaw::Fixed {
            angle: Qty::from_raw(angle),
        },
        range: None,
        max_rate: None,
        panels: vec![],
        motion: Some(SolarJointMotion {
            pivot: Vec3::new(0.0, 0.0, 2.0),
            boxes: boxes.iter().map(|b| (*b).to_owned()).collect(),
        }),
    };
    let quarter = std::f64::consts::FRAC_PI_2;
    a.joints = vec![
        fixed("ROOT", None, Vec3::Z, quarter, &[]),
        fixed("PADDLE", Some("ROOT"), Vec3::X, angle, &["PADDLE"]),
    ];
    let one = power(&caster(angle), Vec3::Z);
    assert!(
        close(power(&a, Vec3::Z), one),
        "{} {one}",
        power(&a, Vec3::Z)
    );
}

/// 角度の差 δ で各角が動く距離は 2 R sin(δ/2) 以下です。垂直投影は距離を広げず、
/// 影の両側の縁が動くので、日照割合の誤差は 2 × その距離 / セルの幅以下です。
#[test]
fn nearest_shadow_pose_respects_the_projected_edge_bound() {
    let mut approx = caster(0.0);
    approx.joints[0].law = SolarJointLaw::SunTracking { track: Vec3::Z };
    let cache = approx.shading().unwrap();
    let mut state = approx.joint_state();
    let mut previous = None;
    let radius = 0.01_f64.hypot(0.25);
    let bound = 4.0 * radius * (super::shading::SHADOW_ANGLE_STEP / 4.0).sin();
    for deg in [16.0_f64, 17.0, 18.0, 19.0] {
        let angle = deg.to_radians();
        // 追う向きを使って角度を設定し、同じ真上の日射で影の幾何だけを比べます。
        let aim = Vec3::new(angle.sin(), 0.0, angle.cos());
        approx.advance_joints(&mut state, 0.0, aim);
        let pose = cache.at(&state);
        let exact = power(&caster(angle), Vec3::Z) / 408.3;
        let error = (pose.lit(0, Vec3::Z) - exact).abs();
        assert!(error > 0.0 && error <= bound, "{error} vs {bound}");
        if let Some(prev) = previous {
            assert_eq!(std::rc::Rc::ptr_eq(&prev, &pose), deg != 18.0);
        }
        previous = Some(pose);
    }
}

#[test]
fn tracking_generation_uses_the_moved_shadows_and_reports_the_same_samples() {
    let mut a = behind_body();
    a.solar_flux = Some(Qty::from_raw(1361.0));
    let samples: Vec<_> = [45.0_f64, 50.0, 45.0]
        .into_iter()
        .enumerate()
        .map(|(i, deg)| {
            let angle = deg.to_radians();
            TimelineSample {
                central: sat_astro::ephem::CentralBody::Earth,
                t_s: i as f64,
                epoch: sat_astro::time::Epoch { j2000_s: 0.0 },
                r_eci: Vec3::X,
                v_eci: Vec3::Y,
                sun_dir_eci: Vec3::new(angle.cos(), 0.0, angle.sin()),
                sun_distance_m: 1.0,
                sunlit: 1.0,
                shadow: sat_astro::shadow::ShadowFactors::central_only(1.0),
                q_body_to_eci: Quat::IDENTITY,
            }
        })
        .collect();
    let mut written = a.clone();
    written.joints[0].motion = None;
    let mut unblocked = a.clone();
    unblocked
        .shadowing
        .as_mut()
        .unwrap()
        .boxes
        .retain(|b| b.id != "BODY");
    let mut unblocked_written = written.clone();
    unblocked_written.shadowing = unblocked.shadowing.clone();
    let tracked = SolarProfile::build(&a, &samples, None);
    let from_written = SolarProfile::build(&written, &samples, None);
    let unobstructed = SolarProfile::build(&unblocked, &samples, None);
    assert_eq!(from_written.panel_bol[0], vec![0.0; samples.len()]);
    assert!(tracked.panel_bol[0].iter().all(|p| *p > 0.0));
    assert_eq!(tracked.panel_bol, unobstructed.panel_bol);
    assert_eq!(
        tracked.panel_bol,
        SolarProfile::build(&unblocked_written, &samples, None).panel_bol
    );
    let shade = tracked.shadowing.unwrap();
    assert_eq!(shade.parts[0].min.value(), 1.0);
    assert_eq!(shade.parts[0].samples as usize, samples.len());
    assert!(shade.casters.is_empty());
    assert_eq!(from_written.shadowing.unwrap().casters, vec!["BODY"]);
}
