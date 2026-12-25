//! 円錐の頂点の指定（`cone_apex`）と、1 部品の複数のノズル（`nozzles`）: 遮りの判定と、3D に描く円錐が同じ頂点・軸・半角を使うこと。
//!
//! 配置（枠 `FRAME` は一辺 2 m の箱。`THR` は x = 0.5 m、一辺 0.1 m、z 軸まわりに 90° 回して取り付ける: 部品の +x は機体の +y）:
//! - `UP`: z = 1.5 m、x = 0.5 m、一辺 0.2 m（z ∈ [1.4, 1.6]）
//! - `SIDE`: y = 1.5 m、x = 0.5 m、一辺 0.2 m（y ∈ [1.4, 1.6]）

use fune_model::Design;
use fune_projection::structure::{DrawnCone, drawn_cones};
use fune_projection::{Context, structure};
use fune_store::FileSet;
use fune_store::read::design_of;
use sat_analysis::spec::Analysis;
use sat_analysis::structure::cone_clearance::{
    ConeClearance, ConeClearanceOutput, ConeKind, ConeSkipReason,
};
use sat_astro::math::Vec3;

const FRAME: &str = "[attr]\nsize = { x = 2.0, y = 2.0, z = 2.0, unit = \"m\" }\n";
const S: f64 = std::f64::consts::FRAC_1_SQRT_2;

fn part(kind: &str, attr: &str) -> String {
    format!(
        "kind = \"{kind}\"\n\n[mount]\non = \"FRAME\"\n\n[pose]\nposition = {{ x = 0.5, y = 0.0, z = 0.0 }}\norientation = {{ w = {S}, x = 0.0, y = 0.0, z = {S} }}\n\n[attr]\n{attr}"
    )
}

fn block(y: f64, z: f64) -> String {
    format!(
        "[mount]\non = \"FRAME\"\n\n[pose]\nposition = {{ x = 0.5, y = {y}, z = {z} }}\n\n[attr]\nsize = {{ x = 0.2, y = 0.2, z = 0.2, unit = \"m\" }}\n"
    )
}

fn design(thr: &str) -> Design {
    let mut set = FileSet::new();
    set.insert("fune.toml", "[project]\nname = \"t\"\n");
    set.insert("parts/FRAME.toml", FRAME);
    set.insert("parts/THR.toml", thr);
    set.insert("parts/UP.toml", block(0.0, 1.5));
    set.insert("parts/SIDE.toml", block(1.5, 0.0));
    design_of(&set)
}

/// 判定の結果と、描く円錐を機体座標に直したもの（頂点・軸）。
fn run(d: &Design) -> (ConeClearanceOutput, Vec<(DrawnCone, Vec3, Vec3)>) {
    let resolved = fune_model::resolve(d);
    let ctx = Context::bare(d, resolved.in_configuration(None));
    let input = structure::cone_clearance(&ctx).expect("readable");
    let p = &ctx.resolved.parts["THR"];
    let at = structure::placed(&ctx, p);
    let drawn = drawn_cones(&ctx, p)
        .into_iter()
        .map(|c| {
            let (apex, axis) = (
                at.position + at.orientation.rotate(c.apex),
                at.orientation.rotate(c.axis),
            );
            (c, apex, axis)
        })
        .collect();
    (ConeClearance::run(&input).unwrap(), drawn)
}

/// 判定した円錐と描く円錐が、数・頂点・軸・半角まで同じ。
fn assert_same(out: &ConeClearanceOutput, drawn: &[(DrawnCone, Vec3, Vec3)]) {
    assert_eq!(out.cones.len(), drawn.len());
    for (judged, (c, apex, axis)) in out.cones.iter().zip(drawn) {
        assert_eq!((judged.kind, &judged.nozzle), (c.kind, &c.nozzle));
        assert!((judged.apex - *apex).norm() < 1e-12, "{judged:?} {apex:?}");
        assert!((judged.cone_axis - *axis).norm() < 1e-12);
        assert!((judged.half_angle.value() - c.half_angle).abs() < 1e-12);
    }
}

fn close(a: Vec3, b: [f64; 3]) {
    assert!((a - Vec3::from_array(b)).norm() < 1e-12, "{a:?} != {b:?}");
}

const SIZE: &str = "size = { x = 0.1, y = 0.1, z = 0.1, unit = \"m\" }\n";

/// 頂点を書かなければ、判定も表示も軸が箱から出る点（部品の +x = 機体の +y へ 0.05 m）。書けばその点（部品 → 機体に回す）。
#[test]
fn a_sensor_apex_is_the_box_exit_or_the_written_point() {
    let sensor = "boresight = { x = 1.0, y = 0.0, z = 0.0 }\nfov_half_angle = { value = 10.0, unit = \"deg\" }\n";
    let (out, drawn) = run(&design(&part("star_tracker", &format!("{SIZE}{sensor}"))));
    assert_same(&out, &drawn);
    close(out.cones[0].apex, [0.5, 0.05, 0.0]);
    assert_eq!(out.cones[0].obstructions[0].part, "SIDE");

    let apex = "cone_apex = { x = 200.0, y = 30.0, z = 0.0, unit = \"mm\" }\n";
    let (out, drawn) = run(&design(&part(
        "star_tracker",
        &format!("{SIZE}{apex}{sensor}"),
    )));
    assert_same(&out, &drawn);
    // 部品の (0.2, 0.03, 0) は、機体では (0.5 − 0.03, 0.2, 0)
    close(out.cones[0].apex, [0.47, 0.2, 0.0]);
    // SIDE の手前の面 y = 1.4 m まで 1.2 m（軸 x = 0.47 は箱 x ∈ [0.4, 0.6] に入る）
    let o = &out.cones[0].obstructions[0];
    assert!((o.min_distance.value() - 1.2).abs() < 1e-9);
}

/// 斜めの視線と、大きさの無い部品（部品の原点から）でも、判定と表示の頂点は同じ。
#[test]
fn oblique_axes_and_parts_without_a_size_agree_too() {
    let sensor = "boresight = { x = 0.6, y = 0.0, z = 0.8 }\nfov_half_angle = { value = 10.0, unit = \"deg\" }\n";
    let (out, drawn) = run(&design(&part("camera", &format!("{SIZE}{sensor}"))));
    assert_same(&out, &drawn);
    // z の面に先に出る: 0.05 / 0.8 = 0.0625 m
    close(out.cones[0].apex, [0.5, 0.0375, 0.05]);
    let (out, drawn) = run(&design(&part("camera", sensor)));
    assert_same(&out, &drawn);
    close(out.cones[0].apex, [0.5, 0.0, 0.0]);
}

/// `direction` だけのスラスタの噴流は 1 つで、推力の逆へ出る。頂点を書けばそこから。
#[test]
fn a_thruster_without_nozzles_has_one_plume_against_the_thrust() {
    let thruster = "direction = { x = -1.0, y = 0.0, z = 0.0 }\nplume_half_angle = { value = 20.0, unit = \"deg\" }\ncone_apex = { x = 0.0, y = 0.0, z = 40.0, unit = \"mm\" }\n";
    let (out, drawn) = run(&design(&part("thruster", &format!("{SIZE}{thruster}"))));
    assert_same(&out, &drawn);
    assert_eq!(out.cones.len(), 1);
    assert_eq!(
        (out.cones[0].kind, &out.cones[0].nozzle),
        (ConeKind::Plume, &None)
    );
    close(out.cones[0].cone_axis, [0.0, 1.0, 0.0]);
    close(out.cones[0].apex, [0.5, 0.0, 0.04]);
}

/// 2 本のノズル: 位置・半角はノズルのもの、無ければ部品の値。違う部品に当たれば、ノズルごとに出る。
#[test]
fn each_nozzle_has_its_own_plume() {
    let thruster = "direction = { x = 0.0, y = 0.0, z = -1.0 }\nplume_half_angle = { value = 20.0, unit = \"deg\" }\n\n[attr.nozzles]\nside = { exhaust = { x = 1.0, y = 0.0, z = 0.0 }, half_angle = { value = 5.0, unit = \"deg\" } }\nup = { exhaust = { x = 0.0, y = 0.0, z = 1.0 }, position = { x = 0.0, y = 0.0, z = 60.0, unit = \"mm\" } }\n";
    let (out, drawn) = run(&design(&part("thruster", &format!("{SIZE}{thruster}"))));
    assert_same(&out, &drawn);
    let of = |name: &str| {
        out.cones
            .iter()
            .find(|c| c.nozzle.as_deref() == Some(name))
            .unwrap()
    };
    close(of("side").apex, [0.5, 0.05, 0.0]);
    close(of("up").apex, [0.5, 0.0, 0.06]);
    assert!((of("side").half_angle.value() - 5f64.to_radians()).abs() < 1e-12);
    assert!((of("up").half_angle.value() - 20f64.to_radians()).abs() < 1e-12);
    assert_eq!(of("side").obstructions[0].part, "SIDE");
    assert_eq!(of("up").obstructions[0].part, "UP");
    let keys: Vec<&str> = out.checks.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ["obstruction:THR:SIDE", "obstruction:THR:UP"]);
    assert!(out.checks[0].message.contains("nozzle `side`"));
}

/// 半角がどこにも無いノズルだけを、名前つきで「判定していない」一覧に残す（描きもしない）。
#[test]
fn a_nozzle_without_any_half_angle_is_listed_by_name() {
    let thruster = "[attr.nozzles]\na = { exhaust = { x = 1.0, y = 0.0, z = 0.0 }, half_angle = { value = 5.0, unit = \"deg\" } }\nb = { exhaust = { x = 0.0, y = 0.0, z = 1.0 } }\n";
    let (out, drawn) = run(&design(&part("propulsion_thruster", thruster)));
    assert_same(&out, &drawn);
    assert_eq!(out.skipped_carriers.len(), 1);
    assert_eq!(out.skipped_carriers[0].nozzle.as_deref(), Some("b"));
    assert_eq!(out.skipped_carriers[0].reason, ConeSkipReason::NoHalfAngle);
}

/// 書かれているのに読めない頂点・ノズルは、既定の頂点や 1 本の噴流に替えず、不足入力になる（描きもしない）。
#[test]
fn unreadable_values_are_reported_not_replaced() {
    let plume = "direction = { x = 0.0, y = 0.0, z = -1.0 }\nplume_half_angle = { value = 20.0, unit = \"deg\" }\n";
    for (attr, bad) in [
        (
            "cone_apex",
            "cone_apex = { x = 1.0, y = 0.0, z = 0.0, unit = \"kg\" }\n",
        ),
        ("cone_apex", "cone_apex = { x = 1.0, y = 0.0, z = 0.0 }\n"),
        (
            "cone_apex",
            "cone_apex = { x = 0.0, y = nan, z = 0.0, unit = \"m\" }\n",
        ),
        (
            "nozzles",
            "nozzles = { a = { exhaust = { x = nan, y = 0.0, z = 1.0 } } }\n",
        ),
        (
            "nozzles",
            "nozzles = { a = { exhaust = { x = 0.0, y = 0.0, z = 1.0 }, position = { x = 1.0, y = 0.0, z = 0.0, unit = \"kg\" } } }\n",
        ),
    ] {
        let d = design(&part("thruster", &format!("{SIZE}{plume}{bad}")));
        let resolved = fune_model::resolve(&d);
        let ctx = Context::bare(&d, resolved.in_configuration(None));
        let missing = structure::cone_clearance(&ctx).unwrap_err().into_vec();
        assert_eq!(missing.len(), 1, "{bad}");
        assert!(format!("{:?}", missing[0]).contains(attr), "{missing:?}");
        assert!(drawn_cones(&ctx, &ctx.resolved.parts["THR"]).is_empty());
    }
}

/// 読めないノズルは噴流だけを消し、同じ部品の視野は描く。頂点が読めなければ、それを使う視野も描かない。
#[test]
fn an_unreadable_nozzle_does_not_hide_the_field_of_view() {
    let fov = "boresight = { x = 0.0, y = 0.0, z = 1.0 }\nfov_half_angle = { value = 10.0, unit = \"deg\" }\nplume_half_angle = { value = 20.0, unit = \"deg\" }\n";
    let nozzles = |unit: &str| {
        format!(
            "nozzles = {{ a = {{ exhaust = {{ x = 0.0, y = 0.0, z = 1.0 }}, position = {{ x = 1.0, y = 0.0, z = 0.0, unit = \"{unit}\" }} }} }}\n"
        )
    };
    let kinds = |attr: &str| {
        let d = design(&part("thruster", &format!("{SIZE}{fov}{attr}")));
        let resolved = fune_model::resolve(&d);
        let ctx = Context::bare(&d, resolved.in_configuration(None));
        drawn_cones(&ctx, &ctx.resolved.parts["THR"])
            .iter()
            .map(|c| c.kind)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(&nozzles("m")),
        [ConeKind::Plume, ConeKind::FieldOfView]
    );
    assert_eq!(kinds(&nozzles("kg")), [ConeKind::FieldOfView]);
    // 位置を書いたノズルは `cone_apex` を使わないので、その噴流だけが残る
    let bad_apex = "cone_apex = { x = 1.0, y = 0.0, z = 0.0, unit = \"kg\" }\n";
    assert_eq!(
        kinds(&format!("{}{bad_apex}", nozzles("m"))),
        [ConeKind::Plume]
    );
}

/// 読めない `cone_apex` は、それを使う円錐だけに効く: どのノズルにも位置があれば判定でき、1 本でも無ければ不足入力になる
/// （位置のあるノズルは描く）。
#[test]
fn an_unreadable_apex_matters_only_to_the_nozzles_that_use_it() {
    let nozzle = |name: &str, position: &str| {
        format!("{name} = {{ exhaust = {{ x = 0.0, y = 0.0, z = 1.0 }}{position} }}")
    };
    let at = ", position = { x = 0.0, y = 0.0, z = 0.1, unit = \"m\" }";
    for (b, judged) in [(at, true), ("", false)] {
        let d = design(&part(
            "thruster",
            &format!(
                "{SIZE}plume_half_angle = {{ value = 20.0, unit = \"deg\" }}\ncone_apex = {{ x = 1.0, y = 0.0, z = 0.0, unit = \"kg\" }}\nnozzles = {{ {}, {} }}\n",
                nozzle("a", at),
                nozzle("b", b)
            ),
        ));
        let resolved = fune_model::resolve(&d);
        let ctx = Context::bare(&d, resolved.in_configuration(None));
        assert_eq!(structure::cone_clearance(&ctx).is_ok(), judged);
        let names: Vec<_> = drawn_cones(&ctx, &ctx.resolved.parts["THR"])
            .into_iter()
            .filter_map(|c| c.nozzle)
            .collect();
        assert_eq!(names, if judged { vec!["a", "b"] } else { vec!["a"] });
    }
}

/// 判定できない半角（90° 以上）の噴流は、判定の一覧に理由つきで残り、3D にも描かない。
#[test]
fn a_plume_that_cannot_be_judged_is_not_drawn() {
    for (deg, judged) in [(89.0, 1), (90.0, 0)] {
        let (out, drawn) = run(&design(&part(
            "thruster",
            &format!(
                "{SIZE}direction = {{ x = 0.0, y = 0.0, z = -1.0 }}\nplume_half_angle = {{ value = {deg:?}, unit = \"deg\" }}\n"
            ),
        )));
        assert_eq!((out.cones.len(), drawn.len()), (judged, judged), "{deg}");
        assert_eq!(out.skipped_carriers.len(), 1 - judged);
    }
}
