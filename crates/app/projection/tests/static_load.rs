//! 試験用の取付の木で締結ごとの荷重・余裕・搭載推薬を手計算と比べる。

use fune_model::Design;
use fune_projection::{Context, structure};
use fune_store::{FileSet, read::design_of};
use sat_analysis::spec::{Analysis, Verdict};
use sat_analysis::structure::StaticLoad;
use sat_analysis::structure::static_load::StaticLoadOutput;
use sat_astro::constants::G0;

fn design(load: &str, tank_kind: bool, catalog_allowable: &str) -> Design {
    design_rooted(load, tank_kind, catalog_allowable, "BUS")
}

/// 取付の木の根の部品の ID を `root` にした設計。
fn design_rooted(load: &str, tank_kind: bool, catalog_allowable: &str, root: &str) -> Design {
    let mut files = FileSet::new();
    files.insert(
        "fune.toml",
        "[project]\nname = 'test'\n[[catalog]]\nname = 'local'\npath = 'catalog'\n",
    );
    files.insert("conditions/launch.toml", "launcher = 'local/launcher'\nload_axial = { value = 6, unit = 'g0' }\nload_lateral = { value = 2, unit = 'g0' }\nsafety_factor_yield = 1.25\nsafety_factor_ultimate = 1.5\n");
    files.insert(
        "catalog/launcher.toml",
        format!("kind = 'launcher'\n[attr]\n{catalog_allowable}"),
    );
    files.insert(
        "analysis/structure.toml",
        "fastener_allowable = { value = 500, unit = 'N' }\n",
    );
    files.insert(format!("parts/{root}.toml"), "[mount_points.TOP]\nposition = { x = 0, y = 0, z = 1, unit = 'm' }\n[attr]\nmass = { value = 2, unit = 'kg' }\n");
    files.insert("parts/BRACKET.toml", format!("[mount]\non = '{root}'\npoint = 'TOP'\n{load}\n[pose]\nposition = {{ x = 0, y = 0, z = 1, unit = 'm' }}\n[attr]\nmass = {{ value = 1, unit = 'kg' }}\n"));
    let tank = if tank_kind {
        "kind = 'propellant_tank'\ncount = 2\n"
    } else {
        ""
    };
    let propellant = if tank_kind {
        "tank_volume = { value = 5, unit = 'L' }\npropellant_mass = { value = 2, unit = 'kg' }\n"
    } else {
        ""
    };
    files.insert("parts/TANK.toml", format!("{tank}[mount]\non = 'BRACKET'\n[pose]\nposition = {{ x = 0, y = 0, z = 2, unit = 'm' }}\n[attr]\nmass = {{ value = 1, unit = 'kg' }}\n{propellant}"));
    design_of(&files)
}

fn run(design: &Design) -> StaticLoadOutput {
    let resolved = fune_model::resolve(design);
    let ctx = Context::new(design, &resolved, None).unwrap();
    StaticLoad::run(&structure::static_load(&ctx).unwrap()).unwrap()
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

#[test]
fn wet_subtree_moment_and_fastener_margins() {
    let d = design(
        "[mount.load]\nfastener_count = 4\nallowable_shear = { value = 80, unit = 'N' }\nallowable_tension = { value = 150, unit = 'N' }\nultimate_tension = { value = 100, unit = 'N' }\nultimate_moment = { value = 300, unit = 'N*m' }\n",
        true,
        "launch_allowable_axial = { value = 700, unit = 'N' }\n",
    );
    let out = run(&d);
    let connection = out
        .mounts
        .iter()
        .find(|m| m.part.as_deref() == Some("BRACKET"))
        .unwrap();
    // タンクは乾燥 2 kg に搭載推薬 2 kg。ブラケットの接続は 5 kg、機体全体で 7 kg。
    let lv = out.mounts.iter().find(|m| m.mount == "LV").unwrap();
    let tank_mount = out.mounts.iter().find(|m| m.mount == "BRACKET").unwrap();
    assert_eq!(tank_mount.carried_mass.value(), 4.0);
    assert_eq!(connection.carried_mass.value(), 5.0);
    assert_eq!(lv.carried_mass.value(), 7.0);
    near(
        lv.margin_axial.unwrap().value(),
        700.0 / (1.25 * 7.0 * G0 * 6.0) - 1.0,
    );
    let shear = 5.0 * G0 * 2.0 / 4.0;
    let tension = 5.0 * G0 * 6.0 / 4.0;
    // 取付点からブラケットは 1 m、タンクは 3 m。重心の腕は (1+4*3)/5 m。
    let moment = (1.0 + 4.0 * 3.0) * G0 * 2.0;
    near(connection.shear_per_fastener.unwrap().value(), shear);
    near(connection.tension_per_fastener.unwrap().value(), tension);
    near(connection.moment.value(), moment);
    near(
        connection.margin_lateral.unwrap().value(),
        80.0 / (1.25 * shear) - 1.0,
    );
    near(
        connection.margin_axial.unwrap().value(),
        100.0 / (1.5 * tension) - 1.0,
    );
    near(
        connection.margin_moment.unwrap().value(),
        300.0 / (1.5 * moment) - 1.0,
    );
    assert_eq!(connection.min_margin, connection.margin_moment);
    assert_eq!(connection.verdict, Some(Verdict::Violation));
}

#[test]
fn legacy_numbers_and_unrated_launch_interface() {
    let out = run(&design("", false, ""));
    let branch = out.mounts.iter().find(|m| m.mount == "BUS").unwrap();
    let lateral = 2.0 * G0 * 2.0;
    assert_eq!(branch.carried_mass.value(), 2.0);
    assert_eq!(branch.axial.value(), 2.0 * G0 * 6.0);
    assert_eq!(branch.lateral.value(), lateral);
    assert_eq!(branch.moment.value(), 0.0);
    assert_eq!(
        branch.margin_lateral.unwrap().value(),
        500.0 / (1.25 * lateral) - 1.0
    );
    let note = out
        .checks
        .iter()
        .find(|c| c.key == "interface:BUS")
        .unwrap();
    assert!(note.message.contains("assumes a single fastener"));
    assert_eq!(note.verdict, Verdict::Ok);
    let lv = out.mounts.iter().find(|m| m.mount == "LV").unwrap();
    assert_eq!(lv.carried_mass.value(), 4.0);
    assert_eq!(lv.lateral.value(), 4.0 * G0 * 2.0);
    assert_eq!(lv.min_margin, None);
    assert_eq!(lv.verdict, None);
    let note = out.checks.iter().find(|c| c.key == "interface:LV").unwrap();
    assert_eq!(note.verdict, Verdict::Warning);
    assert!(note.message.contains("No allowable values are given"));
}

/// 質量の属性を持たない部品が取付の途中にあっても、その先の質量は打ち上げ機の接点まで届く。
#[test]
fn a_massless_part_in_the_mounting_chain_passes_the_mass_through() {
    let mut d = design("", false, "");
    d.parts.get_mut("BRACKET").unwrap().attr.remove("mass");
    let out = run(&d);
    let lv = out.mounts.iter().find(|m| m.mount == "LV").unwrap();
    assert_eq!(lv.carried_mass.value(), 4.0 - 1.0);
}

/// `LV` は打ち上げ機の名前に予約してある。既存の設計に `LV` という名前の部品があれば `fune check` は誤りにして、名前を変えるよう促す。
/// 予約する名前は、解析の結果の取付先の名前（`LAUNCH_VEHICLE_MOUNT`）と同じ（どちらも見られる箇所で一致を確かめる）。
#[test]
fn a_part_named_lv_is_a_check_error_and_the_reserved_name_matches_the_analysis() {
    assert_eq!(
        fune_model::id::LAUNCH_VEHICLE_ID,
        sat_analysis::structure::static_load::LAUNCH_VEHICLE_MOUNT
    );
    let d = design_rooted("", false, "", "LV");
    let diagnostics = fune_model::check(&d);
    let found = diagnostics
        .iter()
        .find(|x| x.code == "id.invalid" && x.message.contains("launch vehicle"))
        .unwrap_or_else(|| panic!("{diagnostics:?}"));
    assert!(found.message.contains("rename"), "{}", found.message);
}
