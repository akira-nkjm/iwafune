//! 形状データの書き出し（`geometry::parts`）: 取付の連鎖をたどった配置、1 台あたりの値、形態、読めない値と書かれていない値の一覧。

use fune_model::Design;
use fune_projection::Context;
use fune_projection::geometry::{self, GeometryPart};
use fune_store::FileSet;
use fune_store::read::design_of;
use sat_analysis::structure::BodyShape;
use std::collections::BTreeMap;

const KIND: &str = "[unit]\nrequired = [\"mass\"]\noptional = [\"size\", \"shape\", \"shape_axis\", \"power\", \"rf_output\", \"heat_fraction\", \"specific_heat\", \"absorptivity\", \"emissivity\", \"temp_op\", \"temp_survival\"]\nstates = [\"off\", \"on\"]\n";
/// z 軸まわりに +90° 回し、x = 1 m に置いた板
const PANEL: &str = "kind = \"unit\"\n[pose]\nposition = { x = 1.0, y = 0.0, z = 0.0 }\norientation = { w = 0.7071067811865476, x = 0.0, y = 0.0, z = 0.7071067811865476 }\n[attr]\nmass = { value = 1000.0, unit = \"g\" }\nsize = { x = 200.0, y = 100.0, z = 10.0, unit = \"mm\" }\n";
/// 板の上で x = 0.1 m の円柱 2 台
const UNIT: &str = "kind = \"unit\"\ncount = 2\n[mount]\non = \"PANEL\"\n[pose]\nposition = { x = 0.1, y = 0.0, z = 0.0 }\n[attr]\nmass = { value = 0.5, unit = \"kg\" }\nsize = { x = 0.1, y = 0.1, z = 0.2, unit = \"m\" }\nshape = \"cylinder\"\npower = { off = { value = 0.0, unit = \"W\" }, on = { value = 10.0, unit = \"W\" } }\nrf_output = { off = { value = 0.0, unit = \"W\" }, on = { value = 2.0, unit = \"W\" } }\ntemp_op = { min = -20.0, max = 50.0, unit = \"degC\" }\n";
/// UNIT を板の x = 0.3 m へ動かす形態
const MOVED: &str = "label = \"Moved\"\n[pose.UNIT]\nposition = { x = 0.3, y = 0.0, z = 0.0 }\n";

fn design(extra: &[(&str, &str)]) -> Design {
    let mut set = FileSet::new();
    set.insert("fune.toml", "[project]\nname = \"t\"\n");
    for (path, text) in [
        ("defs/kinds.toml", KIND),
        ("parts/PANEL.toml", PANEL),
        ("parts/UNIT.toml", UNIT),
        ("configurations/MOVED.toml", MOVED),
    ]
    .iter()
    .chain(extra)
    {
        set.insert(*path, *text);
    }
    design_of(&set)
}

fn export(
    d: &Design,
    configuration: Option<&str>,
) -> (BTreeMap<String, GeometryPart>, Vec<String>) {
    let resolved = fune_model::resolve(d);
    let ctx = Context::bare(d, resolved.in_configuration(configuration));
    let (parts, missing) = geometry::parts(&ctx, configuration);
    (
        parts.into_iter().map(|p| (p.id.clone(), p)).collect(),
        missing.into_vec().into_iter().map(|m| m.path).collect(),
    )
}

fn close(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() < 1e-12, "{a:?} != {b:?}");
    }
}

/// 板は +90° 回っているので、板の x = 0.1 m は機体の y = 0.1 m。質量と発熱は 1 台あたり（10 − 2 = 8 W）、単位は SI。
#[test]
fn placement_follows_the_mount_and_values_are_si_per_unit() {
    let (parts, missing) = export(&design(&[]), None);
    assert!(missing.is_empty(), "{missing:?}");
    let panel = &parts["PANEL"];
    close(&panel.size.unwrap(), &[0.2, 0.1, 0.01]);
    assert_eq!((panel.mass, panel.shape), (Some(1.0), Some(BodyShape::Box)));
    assert!(panel.mount.is_none() && panel.dissipation.is_none());

    let unit = &parts["UNIT"];
    close(&unit.position, &[1.0, 0.1, 0.0]);
    let half = std::f64::consts::FRAC_1_SQRT_2;
    close(&unit.orientation, &[half, 0.0, 0.0, half]);
    assert_eq!((unit.count, unit.mass), (2, Some(0.5)));
    // 軸を書いていない円柱は z
    assert_eq!(unit.shape, Some(BodyShape::CylinderZ));
    assert_eq!(unit.mount.as_ref().unwrap().on, "PANEL");
    let heat = unit.dissipation.as_ref().unwrap();
    assert_eq!(heat.default, None);
    assert_eq!((heat.by_state["off"], heat.by_state["on"]), (0.0, 8.0));
    close(&unit.temp_op.unwrap(), &[253.15, 323.15]);
    assert_eq!(unit.temp_survival, None);
}

/// 形態を選ぶと、その形態の姿勢で置く。
#[test]
fn a_configuration_moves_the_parts() {
    let (parts, _) = export(&design(&[]), Some("MOVED"));
    close(&parts["UNIT"].position, &[1.0, 0.3, 0.0]);
}

/// 板の `fixed` の関節を z 軸まわりに 90° 回すと、板は 180° の姿勢になり、載っている部品は板の原点（x = 1 m）のまわりに回って
/// 機体の x = 0.9 m へ動く。範囲の外の角度は一覧に出し、書かれた姿勢のままにする。
#[test]
fn a_fixed_joint_turns_its_part_and_the_parts_on_it() {
    let joint = |angle: &str| {
        format!(
            "{PANEL}[joint]\naxis = {{ x = 0.0, y = 0.0, z = 1.0 }}\nlaw = \"fixed\"\nrange = {{ min = -90.0, max = 90.0, unit = \"deg\" }}\nangle = {{ value = {angle}, unit = \"deg\" }}\n"
        )
    };
    let (parts, missing) = export(&design(&[("parts/PANEL.toml", &joint("90.0"))]), None);
    assert!(missing.is_empty(), "{missing:?}");
    close(&parts["PANEL"].position, &[1.0, 0.0, 0.0]);
    close(&parts["PANEL"].orientation, &[0.0, 0.0, 0.0, 1.0]);
    close(&parts["UNIT"].position, &[0.9, 0.0, 0.0]);

    let (parts, missing) = export(&design(&[("parts/PANEL.toml", &joint("120.0"))]), None);
    assert_eq!(missing.len(), 1, "{missing:?}");
    close(&parts["UNIT"].position, &[1.0, 0.1, 0.0]);
}

/// ファイルごと読めない部品は行に無いので、書き出しから黙って抜けないよう、ファイルを一覧に出す。熱の設定も同じ。
#[test]
fn files_that_cannot_be_read_are_listed() {
    let (parts, missing) = export(&design(&[("parts/UNIT.toml", "kind = \n")]), None);
    assert!(!parts.contains_key("UNIT") && parts.contains_key("PANEL"));
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(missing[0].contains("UNIT"), "{missing:?}");

    let (_, missing) = export(&design(&[("analysis/thermal.toml", "surface = \n")]), None);
    assert_eq!(missing, ["analysis.thermal"]);
}

/// 質量も寸法も無い部品は、行を残して両方を一覧に出す。
#[test]
fn unwritten_mass_and_size_are_listed_and_the_part_stays() {
    let d = design(&[("parts/BARE.toml", "[mount]\non = \"PANEL\"\n")]);
    let (parts, mut missing) = export(&d, None);
    let bare = &parts["BARE"];
    assert_eq!((bare.mass, bare.size, bare.shape), (None, None, None));
    close(&bare.position, &[1.0, 0.0, 0.0]);
    missing.sort();
    assert_eq!(missing, ["BARE.mass", "BARE.size"]);
}

/// 熱になる割合が読めない部品は、電力の全部を発熱にせず `None` にする。次元の違う寸法も値を出さない。
#[test]
fn unreadable_values_are_listed_instead_of_being_guessed() {
    let bad = "kind = \"unit\"\n[attr]\nmass = { value = 1.0, unit = \"kg\" }\nsize = { x = 1.0, y = 1.0, z = 1.0, unit = \"kg\" }\npower = { value = 5.0, unit = \"W\" }\nheat_fraction = { value = 0.5, unit = \"m\" }\n";
    let (parts, mut missing) = export(&design(&[("parts/BAD.toml", bad)]), None);
    let part = &parts["BAD"];
    assert!(part.dissipation.is_none() && part.size.is_none() && part.shape.is_none());
    missing.sort();
    assert_eq!(missing, ["BAD.heat_fraction", "BAD.size"]);
}

/// 有限でない数は、JSON で理由の無い `null` にならないように、値を出さずに名指しする。
#[test]
fn numbers_that_are_not_finite_are_listed() {
    let bad = "kind = \"unit\"\n[attr]\nmass = { value = inf, unit = \"kg\" }\nsize = { x = nan, y = 1.0, z = 1.0, unit = \"m\" }\nspecific_heat = { value = nan, unit = \"J/(kg*K)\" }\ntemp_op = { min = -inf, max = 50.0, unit = \"degC\" }\nabsorptivity = nan\nemissivity = 0.8\n";
    let (parts, mut missing) = export(&design(&[("parts/BAD.toml", bad)]), None);
    let part = &parts["BAD"];
    assert_eq!((part.mass, part.size, part.shape), (None, None, None));
    assert_eq!((part.specific_heat, part.temp_op), (None, None));
    assert_eq!(
        (part.optics.absorptivity, part.optics.emissivity),
        (None, Some(0.8))
    );
    missing.sort();
    assert_eq!(
        missing,
        [
            "BAD.absorptivity",
            "BAD.mass",
            "BAD.size",
            "BAD.specific_heat",
            "BAD.temp_op"
        ]
    );
}

/// 一部の状態だけ電力の単位が誤っていても、読めた状態だけを発熱の表に見せない。
#[test]
fn a_state_whose_power_cannot_be_read_leaves_no_heat() {
    let unit = UNIT.replace(
        "on = { value = 10.0, unit = \"W\" }",
        "on = { value = 10.0, unit = \"kg\" }",
    );
    let (parts, missing) = export(&design(&[("parts/UNIT.toml", &unit)]), None);
    assert!(parts["UNIT"].dissipation.is_none());
    assert_eq!(missing, ["UNIT.power"]);
}

/// 熱の設定に表面材を書いた部品は、面積割合と α/ε を並べる。
#[test]
fn coatings_come_from_the_thermal_settings() {
    let thermal =
        "[coating.white]\nabsorptivity = 0.2\nemissivity = 0.85\n[surface.PANEL]\nwhite = 1.0\n";
    let (parts, missing) = export(&design(&[("analysis/thermal.toml", thermal)]), None);
    assert!(missing.is_empty(), "{missing:?}");
    let optics = &parts["PANEL"].optics;
    assert_eq!(optics.coatings.len(), 1);
    let c = &optics.coatings[0];
    assert_eq!(
        (c.id.as_str(), c.absorptivity, c.emissivity),
        ("white", 0.2, 0.85)
    );
    assert_eq!((c.area_fraction.value(), optics.absorptivity), (1.0, None));
    assert!(parts["UNIT"].optics.coatings.is_empty());

    let bad = thermal.replace("0.85", "nan");
    let (parts, missing) = export(&design(&[("analysis/thermal.toml", &bad)]), None);
    assert!(parts["PANEL"].optics.coatings.is_empty());
    assert_eq!(missing, ["analysis.thermal.coating.white"]);
}

/// 読めない位置・無い取付先・無い取付点・取付の循環は、代わりの値で置いたことを、書いてある所で名指しする。
#[test]
fn a_pose_that_falls_back_is_listed() {
    let unit = |from: &str, to: &str| UNIT.replace(from, to);
    let at = "position = { x = 0.1, y = 0.0, z = 0.0 }";
    for (text, path) in [
        (
            unit(
                at,
                "position = { x = 0.1, y = 0.0, z = 0.0, unit = \"kg\" }",
            ),
            "UNIT.pose",
        ),
        (
            unit(at, "position = { x = nan, y = 0.0, z = 0.0 }"),
            "UNIT.pose",
        ),
        (
            unit(at, "orientation = { w = 2.0, x = 0.0, y = 0.0, z = 0.0 }"),
            "UNIT.pose",
        ),
        (unit("on = \"PANEL\"", "on = \"NOPE\""), "UNIT.mount"),
        (
            unit("on = \"PANEL\"", "on = \"PANEL\"\npoint = \"NOPE\""),
            "UNIT.mount",
        ),
        (unit("on = \"PANEL\"", "on = \"UNIT\""), "UNIT.mount"),
    ] {
        let (parts, missing) = export(&design(&[("parts/UNIT.toml", &text)]), None);
        let unit = &parts["UNIT"];
        assert!(unit.position.iter().all(|v| v.is_finite()), "{text}");
        assert!(unit.orientation.iter().all(|v| v.is_finite()), "{text}");
        assert_eq!(missing, [path], "{text}");
    }
}

/// 使えない取付の代わりの値（docs/geometry.md）: 無い取付点は取付先の原点、無い取付先は機体座標、循環は一回りするまで。
#[test]
fn a_mount_that_cannot_be_used_falls_back_as_documented() {
    for (mount, position) in [
        ("on = \"PANEL\"\npoint = \"NOPE\"", [1.0, 0.1, 0.0]),
        ("on = \"NOPE\"", [0.1, 0.0, 0.0]),
        ("on = \"UNIT\"", [0.1, 0.0, 0.0]),
    ] {
        let text = UNIT.replace("on = \"PANEL\"", mount);
        let (parts, _) = export(&design(&[("parts/UNIT.toml", &text)]), None);
        close(&parts["UNIT"].position, &position);
        assert!(parts["UNIT"].mount.is_some(), "{mount}");
    }
}

/// 形態の姿勢が読めなければ形態のファイルを名指しし、その形態を選ばなければ出さない。取付点の姿勢は、持ち主の部品を名指しする。
#[test]
fn a_pose_is_named_where_it_is_written() {
    let moved = MOVED.replace("z = 0.0 }", "z = 0.0, unit = \"kg\" }");
    let d = design(&[("configurations/MOVED.toml", &moved)]);
    assert!(export(&d, None).1.is_empty());
    assert_eq!(
        export(&d, Some("MOVED")).1,
        ["configurations.MOVED.pose.UNIT"]
    );

    let panel = format!(
        "{PANEL}[mount_points.TOP]\nposition = {{ x = 0.0, y = 0.0, z = 5.0, unit = \"kg\" }}\n"
    );
    let unit = UNIT.replace("on = \"PANEL\"", "on = \"PANEL\"\npoint = \"TOP\"");
    let d = design(&[("parts/PANEL.toml", &panel), ("parts/UNIT.toml", &unit)]);
    let missing = export(&d, None).1;
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(
        missing[0].contains("PANEL") && missing[0].contains("TOP"),
        "{missing:?}"
    );
}

/// 取付先のファイルごと読めなければ、そのファイルの 1 件だけを出す（取付先が無いとは言わない）。
#[test]
fn an_unreadable_mount_target_is_listed_once() {
    let (parts, missing) = export(&design(&[("parts/PANEL.toml", "kind = \n")]), None);
    assert!(parts.contains_key("UNIT"));
    assert_eq!(missing, ["PANEL"]);
}

/// サーモスタット付きのヒータは、熱解析と同じくオンの電力がそのまま発熱（熱になる割合は掛けない）。設定温度が読めなければ値を出さない。
#[test]
fn a_thermostat_heater_gives_the_power_while_on() {
    let heater = |setpoint: &str| {
        format!(
            "kind = \"heater\"\n[attr]\nmass = {{ value = 0.1, unit = \"kg\" }}\nsize = {{ x = 0.1, y = 0.1, z = 0.001, unit = \"m\" }}\npower = {{ off = {{ value = 0.0, unit = \"W\" }}, on = {{ value = 10.0, unit = \"W\" }} }}\nheat_fraction = 0.5\nsetpoint = {setpoint}\n"
        )
    };
    let good = heater("{ min = 0.0, max = 5.0, unit = \"degC\" }");
    let (parts, missing) = export(&design(&[("parts/HTR.toml", &good)]), None);
    assert!(missing.is_empty(), "{missing:?}");
    let heat = parts["HTR"].dissipation.as_ref().unwrap();
    assert_eq!(heat.default, None);
    assert_eq!(heat.by_state, BTreeMap::from([("on".to_owned(), 10.0)]));

    let bad = heater("{ min = 0.0, max = 5.0, unit = \"kg\" }");
    let (parts, missing) = export(&design(&[("parts/HTR.toml", &bad)]), None);
    assert!(parts["HTR"].dissipation.is_none());
    assert_eq!(missing, ["HTR.setpoint"]);

    // 状態に分けない電力は、オンのあいだの電力でもある。電力が無いか、オンの電力だけが無ければ記録する
    let written =
        "power = { off = { value = 0.0, unit = \"W\" }, on = { value = 10.0, unit = \"W\" } }\n";
    assert!(good.contains(written));
    let one = good.replace(written, "power = { value = 10.0, unit = \"W\" }\n");
    let (parts, missing) = export(&design(&[("parts/HTR.toml", &one)]), None);
    assert!(missing.is_empty(), "{missing:?}");
    let heat = parts["HTR"].dissipation.as_ref().unwrap();
    assert_eq!(heat.by_state, BTreeMap::from([("on".to_owned(), 10.0)]));
    for power in ["", "power = { off = { value = 0.0, unit = \"W\" } }\n"] {
        let none = good.replace(written, power);
        let (parts, missing) = export(&design(&[("parts/HTR.toml", &none)]), None);
        assert!(parts["HTR"].dissipation.is_none());
        assert_eq!(missing, ["HTR.power"], "{power}");
    }
}

/// どれかの状態の発熱を計算できなければ、その状態を `default` と読ませないように全体を `None` にする。
#[test]
fn a_state_whose_heat_cannot_be_computed_is_not_left_to_the_default() {
    let bad = "kind = \"unit\"\n[attr]\nmass = { value = 1.0, unit = \"kg\" }\nsize = { x = 1.0, y = 1.0, z = 1.0, unit = \"m\" }\npower = { value = 5.0, unit = \"W\" }\nrf_output = { on = { value = 6.0, unit = \"W\" } }\n";
    let (parts, missing) = export(&design(&[("parts/BAD.toml", bad)]), None);
    assert!(parts["BAD"].dissipation.is_none());
    assert_eq!(missing, ["BAD.power"]);
}
