//! `fixed` の関節の角度が、質量特性の見出し・可動範囲の走査に入ること（#852）。小さな設計の手計算と比べる。
//! 姿勢の解析のスラスタは `thrusters.rs`、入口から出口までは CLI の `joint_attitude.rs` が確かめる。

use fune_model::Design;
use fune_projection::{Context, MissingInputs, structure};
use fune_store::FileSet;
use fune_store::read::design_of;
use sat_analysis::spec::Analysis;
use sat_analysis::structure::MassProperties;
use sat_astro::math::Vec3;

/// 機体 3 kg（点質量、原点）
const FRAME: &str = "[attr]\nmass = { value = 3.0, unit = \"kg\" }\n";
/// 支点が (0.1, 0, 0) の腕。質量は無く、z 軸まわりの関節を持つ
const ARM: &str = "[mount]\non = \"FRAME\"\n\n[pose]\nposition = { x = 0.1, y = 0.0, z = 0.0 }\n";
/// 腕の座標系で (0.4, 0, 0) にある 1 kg の先端。箱は 0.6 × 0.2 × 0.1 m
const TIP: &str = "[mount]\non = \"ARM\"\n\n[pose]\nposition = { x = 0.4, y = 0.0, z = 0.0 }\n\n[attr]\nmass = { value = 1.0, unit = \"kg\" }\nsize = { x = 0.6, y = 0.2, z = 0.1, unit = \"m\" }\n";
fn joint(law: &str) -> String {
    format!("\n[joint]\naxis = {{ x = 0.0, y = 0.0, z = 1.0 }}\nlaw = {law}\n")
}

fn fixed(deg: f64) -> String {
    joint(&format!(
        "\"fixed\"\nangle = {{ value = {deg:?}, unit = \"deg\" }}"
    ))
}

const TRACKING: &str = "\"sun_tracking\"\ntrack = { x = 1.0, y = 0.0, z = 0.0 }\nrange = { min = 0.0, max = 90.0, unit = \"deg\" }";

fn design(arm_joint: &str, tip_joint: &str) -> Design {
    let mut set = FileSet::new();
    set.insert("fune.toml", "[project]\nname = \"t\"\n");
    set.insert("parts/FRAME.toml", FRAME);
    set.insert("parts/ARM.toml", format!("{ARM}{arm_joint}"));
    let (head, attr) = TIP.split_once("[attr]").unwrap();
    set.insert("parts/TIP.toml", format!("{head}{tip_joint}\n[attr]{attr}"));
    design_of(&set)
}

fn mass(d: &Design) -> sat_analysis::structure::MassPropertiesOutput {
    let resolved = fune_model::resolve(d);
    let ctx = Context::bare(d, &resolved);
    MassProperties::run(&structure::mass_properties(&ctx).expect("no missing input")).unwrap()
}

fn near(v: Vec3, x: f64, y: f64, z: f64) {
    let d = (v - Vec3::new(x, y, z)).norm();
    assert!(d < 1e-12, "{v:?} != ({x}, {y}, {z})");
}

/// 先端の中心は、角度 0 で (0.5, 0, 0)、90° で支点 (0.1, 0, 0) のまわりに (0.1, 0.4, 0) へ回る。重心はその 1/4（質量比 1 : 3）。
/// 重心まわりの I_zz は、箱の自身の (0.36 + 0.04)/12 = 1/30 に、換算質量 0.75 kg × 距離² を足す。90° では距離² = 0.17。
/// 箱の辺 x と y も入れ替わる: I_xx = 0.75·0.4² + (0.36 + 0.01)/12（角度 0 では (0.04 + 0.01)/12）。
#[test]
fn the_headline_mass_properties_use_the_written_angle() {
    let written = mass(&design("", "")).summary;
    near(written.center_of_mass, 0.125, 0.0, 0.0);
    assert!((written.inertia.m[0][0] - 0.05 / 12.0).abs() < 1e-12);

    let turned = mass(&design(&fixed(90.0), ""));
    assert!(turned.joint_sweeps.is_empty() && turned.checks.is_empty());
    let s = turned.summary;
    near(s.center_of_mass, 0.025, 0.1, 0.0);
    assert!((s.inertia.m[0][0] - (0.75 * 0.16 + 0.37 / 12.0)).abs() < 1e-12);
    assert!((s.inertia.m[2][2] - (0.75 * 0.17 + 1.0 / 30.0)).abs() < 1e-12);

    // 角度 0 は書かれた姿勢とビット単位で同じ
    let zero = mass(&design(&fixed(0.0), "")).summary;
    assert_eq!(
        serde_json::to_value(&zero).unwrap(),
        serde_json::to_value(&written).unwrap()
    );
}

/// 連鎖した固定の関節は回転を重ねる: 腕 90° と、先端の原点まわりの 90°。先端の位置は腕だけで決まり、箱は合わせて 180° 回るので
/// 辺の向きは角度 0 と同じに戻る（I_xx の箱の分は 0.05/12）。
#[test]
fn chained_fixed_joints_compose() {
    let s = mass(&design(&fixed(90.0), &fixed(90.0))).summary;
    near(s.center_of_mass, 0.025, 0.1, 0.0);
    assert!((s.inertia.m[0][0] - (0.75 * 0.16 + 0.05 / 12.0)).abs() < 1e-12);
}

/// 固定の腕（90°）の上の追尾の関節は、回った先の支点 (0.1, 0.4, 0) のまわりを走査する。支点が先端の重心なので、重心は動かない
/// （支点を回さなければ動く）。
/// 逆に、追尾の腕の上の固定の関節は、走査のどの角度でも効く: 腕が 0° の見出しの箱は 90° 回っている。
#[test]
fn a_tracking_joint_is_swept_from_the_fixed_pose() {
    let out = mass(&design(&fixed(90.0), &joint(TRACKING)));
    let [sweep] = &out.joint_sweeps[..] else {
        panic!("one sweep: {:?}", out.joint_sweeps)
    };
    assert_eq!(sweep.id, "TIP");
    near(sweep.center_of_mass.min, 0.025, 0.1, 0.0);
    near(sweep.center_of_mass.max, 0.025, 0.1, 0.0);

    let out = mass(&design(&joint(TRACKING), &fixed(90.0)));
    near(out.summary.center_of_mass, 0.125, 0.0, 0.0);
    assert!((out.summary.inertia.m[0][0] - 0.37 / 12.0).abs() < 1e-12);
    // 腕の端 90° では先端が (0.1, 0.4, 0) へ行く
    near(out.joint_sweeps[0].center_of_mass.max, 0.125, 0.1, 0.0);
}

/// 範囲の外の固定角は、発電と同じく計算を止め、関節を持つ部品を名指しする。
#[test]
fn an_angle_outside_the_range_is_a_missing_input() {
    let outside = fixed(90.0) + "range = { min = -45.0, max = 45.0, unit = \"deg\" }\n";
    let d = design(&outside, "");
    let resolved = fune_model::resolve(&d);
    let ctx = Context::bare(&d, &resolved);
    let mut m = MissingInputs::new();
    structure::items(&ctx, &mut m);
    let missing = m.into_vec();
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(format!("{missing:?}").contains("ARM"), "{missing:?}");
}

/// 質量のある部品を動かさない固定の関節でも、範囲の外の角度は `structure.mass_properties` を止め、その部品を 1 回だけ名指しする。
/// 範囲の中の角度なら、結果は関節の無い設計と同じ。
#[test]
fn a_fixed_joint_that_moves_no_mass_is_checked_too() {
    let with_pointer = |deg: f64| {
        let mut d = design("", "");
        let mut set = FileSet::new();
        set.insert("fune.toml", "[project]\nname = \"t\"\n");
        set.insert(
            "parts/POINTER.toml",
            fixed(deg) + "range = { min = -45.0, max = 45.0, unit = \"deg\" }\n",
        );
        d.parts.extend(design_of(&set).parts);
        d
    };

    let outside = with_pointer(90.0);
    let resolved = fune_model::resolve(&outside);
    let missing = structure::mass_properties(&Context::bare(&outside, &resolved))
        .expect_err("the angle is outside the range")
        .into_vec();
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert_eq!(missing[0].part.as_deref(), Some("POINTER"));

    let inside = mass(&with_pointer(30.0)).summary;
    assert_eq!(
        serde_json::to_value(&inside).unwrap(),
        serde_json::to_value(mass(&design("", "")).summary).unwrap()
    );
}
