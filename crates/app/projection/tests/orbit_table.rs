//! 時刻ごとの状態の表（`tables/<ID>`）: 書いた単位・座標系・時刻のとおりに SI・ECI の表になること、誤りがファイルと行で示されること。

use fune_model::{Design, Diagnostic, Severity};
use fune_projection::orbit_table::{BuiltTable, build, check};
use fune_store::FileSet;
use fune_store::read::design_of;
use sat_astro::constants::AU;
use sat_astro::ephem::{CentralBody, eci_to_ecliptic_j2000};
use sat_astro::time::Epoch;

const PROJECT: &str = "[project]\nname = \"t\"\nschema = 2\n";
const TOML: &str = "type = \"states\"\ncentral = \"sun\"\nframe = \"ecliptic\"\nepoch = \"2030-01-01T00:00:00Z\"\n\n[units]\ntime = \"d\"\nposition = \"au\"\nvelocity = \"km/s\"\n";

/// 1 au の円軌道の 1 日おきの行（黄道面。au と km/s）。
fn csv() -> String {
    let speed = (CentralBody::Sun.gm() / AU).sqrt();
    let mut out = String::from("time,x,y,z,vx,vy,vz\n");
    for day in 0..5 {
        let a = speed / AU * 86_400.0 * f64::from(day);
        let v = speed / 1e3;
        out += &format!(
            "{day},{},{},0,{},{},0\n",
            a.cos(),
            a.sin(),
            -v * a.sin(),
            v * a.cos()
        );
    }
    out
}

fn design(files: &[(&str, &str)]) -> Design {
    let mut set = FileSet::new();
    set.insert("fune.toml", PROJECT);
    for (p, t) in files {
        set.insert(*p, *t);
    }
    design_of(&set)
}

fn table(toml: &str, csv: &str) -> Design {
    design(&[("tables/T.toml", toml), ("tables/T.csv", csv)])
}

fn built(d: &Design) -> BuiltTable {
    assert!(d.load_diagnostics.is_empty(), "{:?}", d.load_diagnostics);
    assert_eq!(check(d), vec![]);
    build(&d.tables["T"]).unwrap().unwrap()
}

/// `code` の診断が 1 つだけで、ファイルと行と文が合う。
fn only(found: &[Diagnostic], code: &str, file: &str, line: Option<u32>, message: &str) {
    assert_eq!(found.len(), 1, "{found:?}");
    let d = &found[0];
    assert_eq!(
        (d.code.as_str(), d.file.as_deref(), d.line),
        (code, Some(file), line),
        "{d:?}"
    );
    assert!(d.message.contains(message), "{}", d.message);
}

/// 単位は SI へ、黄道の向きは ECI へ直る。時刻は `epoch` からの経過。
#[test]
fn units_frame_and_times_are_converted() {
    let b = built(&table(TOML, &csv()));
    assert_eq!(b.central, CentralBody::Sun);
    assert_eq!(b.time_zero, Epoch::parse("2030-01-01T00:00:00Z").unwrap());
    assert_eq!(b.table.times_s()[2], 2.0 * 86_400.0);
    let s = b.table.states()[4];
    assert!((s.r_eci.norm() / AU - 1.0).abs() < 1e-12);
    // 1 au の円軌道の速さ（29.78 km/s）
    assert!(
        (s.v_eci.norm() - 29_784.7).abs() < 1.0,
        "{}",
        s.v_eci.norm()
    );
    assert!(s.r_eci.z.abs() > 1e9, "the equatorial z is not zero");
    assert!(eci_to_ecliptic_j2000(s.r_eci).z.abs() < 1.0);

    let equatorial = built(&table(&TOML.replace("ecliptic", "equatorial"), &csv()));
    assert_eq!(equatorial.table.states()[4].r_eci.z, 0.0);
}

/// 時刻の列は日時でも書け、同じ表になる。列の並びは自由で、知らない列・空行・`#` の行は読まない。
#[test]
fn dates_and_any_column_order_give_the_same_table() {
    let elapsed = built(&table(TOML, &csv()));
    let toml = TOML
        .replace("epoch = \"2030-01-01T00:00:00Z\"\n", "")
        .replace("time = \"d\"\n", "");
    let mut text = String::from("\u{feff}# from a tool\r\n\r\nmass,vx,vy,vz,x,y,z,time\r\n");
    for (i, row) in csv().lines().skip(1).enumerate() {
        let c: Vec<&str> = row.split(',').collect();
        text += &format!(
            "9.5,{},{},{},{},{},{},2030-01-0{}T00:00:00Z\r\n",
            c[4],
            c[5],
            c[6],
            c[1],
            c[2],
            c[3],
            i + 1
        );
    }
    let dated = built(&table(&toml, &text));
    assert_eq!(dated.time_zero, elapsed.time_zero);
    assert_eq!(dated.table, elapsed.table);
}

/// 読めない行があれば、行を示して、表全体を使わない（残りの行で続けない）。
#[test]
fn an_unreadable_row_makes_the_table_unusable() {
    let bad = csv().replace("\n2,", "\ntwo,");
    let d = table(TOML, &bad);
    only(
        &d.load_diagnostics,
        "table.syntax",
        "tables/T.csv",
        Some(4),
        "`two` in column `time` is not a number",
    );
    assert!(d.tables["T"].rows.is_none());
    assert!(build(&d.tables["T"]).unwrap().is_none());

    let error = |text: &str, line, message| {
        only(
            &table(TOML, text).load_diagnostics,
            "table.syntax",
            "tables/T.csv",
            line,
            message,
        );
    };
    error("", None, "empty");
    error("time,x,y,z,vx,vy\n", Some(1), "no `vz` column");
    error("time,x,y,z,vx,vy,vz,x\n", Some(1), "more than one `x`");
    error("time,x,y,z,vx,vy,vz\n0,1,2\n", Some(2), "3 columns");
    error("time,x,y,z,vx,vy,vz\n0,1,2,3,4,5,NaN\n", Some(2), "`vz`");
}

/// 片方だけのファイルは知らせる。
#[test]
fn a_missing_half_is_reported() {
    let d = design(&[("tables/T.toml", TOML)]);
    only(
        &d.load_diagnostics,
        "table.no_data",
        "tables/T.toml",
        None,
        "tables/T.csv not found",
    );
    let d = design(&[("tables/T.csv", &csv())]);
    only(
        &d.load_diagnostics,
        "table.undeclared",
        "tables/T.csv",
        None,
        "tables/T.toml",
    );
    assert_eq!(d.load_diagnostics[0].severity, Severity::Warning);
}

/// 単位・時刻の誤りは、TOML のキーか CSV の行を示す。
#[test]
fn a_table_that_cannot_be_used_names_the_place() {
    let toml = |from: &str, to: &str, line, message| {
        let d = table(&TOML.replace(from, to), &csv());
        only(
            &check(&d),
            "table.unusable",
            "tables/T.toml",
            Some(line),
            message,
        );
    };
    toml("\"au\"", "\"kg\"", 8, "kg");
    toml("2030-01-01T00:00:00Z", "soon", 4, "soon");
    toml("epoch = \"2030-01-01T00:00:00Z\"\n", "", 6, "needs `epoch`");
    toml("time = \"d\"\n", "", 4, "only for times with a unit");

    let d = table(TOML, &csv().replace("\n3,", "\n1,"));
    only(
        &check(&d),
        "table.unusable",
        "tables/T.csv",
        Some(5),
        "must increase",
    );
}

/// 速度の単位の誤りは、位置の変化と合わないので知らせる。
#[test]
fn a_wrong_velocity_unit_is_warned_about() {
    let d = table(&TOML.replace("km/s", "m/s"), &csv());
    let found = check(&d);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, "table.velocity_mismatch");
    assert_eq!(found[0].severity, Severity::Warning);
    assert_eq!(found[0].file.as_deref(), Some("tables/T.csv"));
}

/// 座標系や中心天体の書き忘れは、既定で埋めずに形の誤りにする。
#[test]
fn the_frame_and_the_central_body_are_required() {
    for key in ["frame = \"ecliptic\"\n", "central = \"sun\"\n"] {
        let d = table(&TOML.replace(key, ""), &csv());
        assert_eq!(d.load_diagnostics[0].code, "toml.schema");
        assert!(d.tables.is_empty());
    }
}
