//! 軌道の出どころ `table`（時刻ごとの状態の表）: `tables/<ID>` の行が、設計の軌道・フェーズの軌道・ケースの元期でそのまま使われること。
//! 表が無い・使えないときは `table` の欄を指す理由つきの不足入力、ケプラー要素が要る解析は「対象外」になること。
//! 設計はコードで書き換える（デモのデータは変えない）。

use fune_model::Design;
use fune_model::design::{
    Case, CentralBodyKind, DataTable, Maneuver, ManeuverCategory, ManeuverConstraints,
    ManeuverMethod, ManeuverTarget, ManeuverTransfer, OrbitSettings, OrbitSource, Phase, TableTime,
};
use fune_model::value::{Quantity, Vector3};
use fune_projection::{
    Context, MissingInput, MissingInputs, comm, maneuver_dates, orbit, power, thermal,
};
use fune_store::FileSet;
use fune_store::read::design_of;
use sat_analysis::comm::LinkBudget;
use sat_analysis::orbit::{Geometry, GeometryOutput};
use sat_analysis::power::OrbitGeneration;
use sat_analysis::spec::Analysis;
use sat_analysis::thermal::ThermalTransient;
use sat_astro::constants::R_EARTH;
use sat_astro::ephem::CentralBody;
use sat_astro::orbit::{Cycle, Trajectory};
use sat_astro::time::Epoch;
use std::path::Path;

const EPOCH: &str = "2030-01-01T00:00:00Z";
const DAY_S: f64 = 86_400.0;
const STEP_S: usize = 60;

const TOML: &str = "type = \"states\"\ncentral = \"earth\"\nframe = \"equatorial\"\nepoch = \"2030-01-01T00:00:00Z\"\n\n[units]\ntime = \"s\"\nposition = \"km\"\nvelocity = \"km/s\"\n";

fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let mut d = fune_store::load(&root)
        .expect("the demo should load")
        .design;
    d.phases.clear();
    // β はケプラー要素の軌道だけのもの
    for c in d.cases.values_mut() {
        c.beta = None;
    }
    let thermal = d.analysis.thermal.as_mut().expect("thermal");
    for c in thermal.cases.values_mut() {
        c.beta = None;
    }
    d
}

fn vector(x: f64, y: f64, z: f64, unit: &str) -> Vector3 {
    Vector3 {
        x,
        y,
        z,
        unit: Some(unit.to_owned()),
        frame: None,
    }
}

/// 高度 550 km・軌道面が赤道から 60° の円軌道の、1 日ぶんの状態ベクトルの軌道。
fn state_orbit() -> OrbitSettings {
    let r = R_EARTH + 550e3;
    let v = (CentralBody::Earth.gm() / r).sqrt();
    let (sin, cos) = 60f64.to_radians().sin_cos();
    OrbitSettings {
        source: Some(OrbitSource::State),
        epoch: Some(EPOCH.to_owned()),
        central: Some(CentralBodyKind::Earth),
        position: Some(vector(r / 1e3, 0.0, 0.0, "km")),
        velocity: Some(vector(0.0, v * cos / 1e3, v * sin / 1e3, "km/s")),
        span: Some(Quantity::new(1.0, "d")),
        ..OrbitSettings::default()
    }
}

fn with_state() -> Design {
    let mut d = demo();
    d.conditions.orbit = Some(state_orbit());
    d
}

/// 上の軌道を 60 秒おきに書き出した表（1 周およそ 95 行。補間の相対誤差は 5e-8）。
fn leo_table() -> DataTable {
    let t = trajectory(&with_state(), None).expect("state orbit");
    let times: Vec<f64> = (0..=86_400).step_by(STEP_S).map(f64::from).collect();
    let mut csv = String::from("time,x,y,z,vx,vy,vz\n");
    for (time, s) in times.iter().zip(t.states_at(&times).expect("states")) {
        let (r, v) = (s.r_eci / 1e3, s.v_eci / 1e3);
        csv += &format!("{time},{},{},{},{},{},{}\n", r.x, r.y, r.z, v.x, v.y, v.z);
    }
    let mut set = FileSet::new();
    set.insert("fune.toml", "[project]\nname = \"t\"\nschema = 2\n");
    set.insert("tables/LEO.toml", TOML);
    set.insert("tables/LEO.csv", csv.as_str());
    let mut d = design_of(&set);
    assert!(d.load_diagnostics.is_empty(), "{:?}", d.load_diagnostics);
    d.tables.remove("LEO").expect("table")
}

fn table_orbit(id: Option<&str>) -> OrbitSettings {
    OrbitSettings {
        source: Some(OrbitSource::Table),
        table: id.map(str::to_owned),
        ..OrbitSettings::default()
    }
}

fn with_table() -> Design {
    let mut d = demo();
    d.tables.insert("LEO".into(), leo_table());
    d.conditions.orbit = Some(table_orbit(Some("LEO")));
    d
}

fn trajectory(d: &Design, case: Option<&str>) -> Result<Trajectory, Vec<MissingInput>> {
    let resolved = fune_model::resolve(d);
    let ctx = Context::new(d, &resolved, case).expect("context");
    let mut m = MissingInputs::new();
    ctx.trajectory(&mut m).ok_or_else(|| m.into_vec())
}

fn geometry(d: &Design) -> GeometryOutput {
    let resolved = fune_model::resolve(d);
    let ctx = Context::new(d, &resolved, None).expect("context");
    Geometry::run(&orbit::geometry(&ctx).expect("input")).expect("geometry")
}

/// 元期・中心天体・期間は表のもので、1 回限り。要素も高度も持たず、行の時刻の状態は行の値、範囲の外はエラー。
#[test]
fn the_table_gives_a_one_off_trajectory() {
    let d = with_table();
    let t = trajectory(&d, None).expect("trajectory");
    assert_eq!(t.epoch(), Epoch::parse(EPOCH).unwrap());
    assert_eq!(t.central(), CentralBody::Earth);
    assert_eq!(t.cycle(), Cycle::OneOff { span_s: DAY_S });
    assert!(t.elements().is_none() && t.altitude_m().is_none());
    let expected = trajectory(&with_state(), None).unwrap();
    for time in [0.0, 60.0, 43_230.0, DAY_S] {
        let (got, want) = (t.state_at(time).unwrap(), expected.state_at(time).unwrap());
        let error = (got.r_eci - want.r_eci).norm();
        assert!(error < 1.0, "{time} s: {error} m");
    }
    assert!(t.state_at(DAY_S + 60.0).is_err());
}

/// 表の軌道の `orbit.geometry` は、表の元の軌道の結果と一致する（距離は補間の誤差の 1 m、角度は 1e-6 rad）。
#[test]
fn orbit_geometry_agrees_with_the_orbit_the_table_was_made_from() {
    let (table, state) = (geometry(&with_table()), geometry(&with_state()));
    assert_eq!((table.legs.len(), state.legs.len()), (1, 1));
    let (a, b) = (&table.legs[0], &state.legs[0]);
    assert_eq!(a.central, b.central);
    assert_eq!(a.span.value(), b.span.value());
    for (x, y) in [
        (&a.earth_distance.min, &b.earth_distance.min),
        (&a.earth_distance.max, &b.earth_distance.max),
        (&a.sun_distance.min, &b.sun_distance.min),
        (&a.sun_distance.max, &b.sun_distance.max),
    ] {
        let error = (x.value.value() - y.value.value()).abs();
        assert!(error < 1.0, "{error} m");
    }
    let error = (a.sep_min.value.value() - b.sep_min.value.value()).abs();
    assert!(error < 1e-6, "{error} rad");
}

/// 時系列の解析（発電・熱・回線）は表の軌道で動く。
#[test]
fn the_time_series_analyses_run_on_a_table() {
    let d = with_table();
    let resolved = fune_model::resolve(&d);
    let ctx = Context::new(&d, &resolved, Some("hot_imaging")).unwrap();
    OrbitGeneration::run(&power::orbit_generation(&ctx).expect("power input")).expect("power");
    ThermalTransient::run(&thermal::transient(&ctx).expect("thermal input")).expect("thermal");
    LinkBudget::run(&comm::link_budget(&ctx).expect("link input")).expect("link");
}

/// ケースの `epoch` は表の途中から始める。表の範囲の外の `epoch` は計算できない（表を延ばさない）。
#[test]
fn a_case_epoch_starts_inside_the_table_only() {
    let mut d = with_table();
    for (id, epoch) in [
        ("inside", "2030-01-01T12:00:00Z"),
        ("outside", "2030-01-03T00:00:00Z"),
    ] {
        let case = Case {
            id: id.into(),
            label: None,
            description: None,
            mode: Some("NOMINAL".into()),
            phase: None,
            side: None,
            thermal_case: None,
            beta: None,
            orbits: None,
            sun_distance: None,
            epoch: Some(epoch.to_owned()),
        };
        d.cases.insert(id.into(), case);
    }
    let resolved = fune_model::resolve(&d);
    let run = |case: &str| {
        let ctx = Context::new(&d, &resolved, Some(case)).unwrap();
        match power::orbit_generation(&ctx) {
            Ok(input) => OrbitGeneration::run(&input)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            Err(m) => Err(format!("{:?}", m.into_vec())),
        }
    };
    assert_eq!(run("inside"), Ok(()));
    let error = run("outside").unwrap_err();
    assert!(error.contains("outside the span of the orbit"), "{error}");
}

/// 表を選んでいない・無い・行が読めない・時刻が昇順でないのは、`table` の欄を指す不足入力で、理由に表の ID が出る。
/// フェーズの軌道なら対象はフェーズの欄。
#[test]
fn an_unusable_table_is_a_missing_input_naming_the_key() {
    let unreadable = DataTable {
        rows: None,
        ..leo_table()
    };
    let mut backwards = leo_table();
    let rows = std::sync::Arc::make_mut(backwards.rows.as_mut().expect("rows"));
    rows[1].time = TableTime::Elapsed(-1.0);
    for (id, table, reason) in [
        (None, None, "Table of states"),
        (Some("LEO"), None, "LEO cannot be read"),
        (Some("LEO"), Some(unreadable), "rows of table LEO"),
        (Some("LEO"), Some(backwards), "Cannot use table LEO"),
    ] {
        let mut d = demo();
        if let Some(t) = table {
            d.tables.insert("LEO".into(), t);
        }
        let phase = Phase {
            id: "CRUISE".into(),
            orbit: Some(table_orbit(id)),
            ..Phase::default()
        };
        d.phases.insert("CRUISE".into(), phase);
        d.conditions.orbit = Some(table_orbit(id));
        let resolved = fune_model::resolve(&d);
        let design = Context::new(&d, &resolved, None).unwrap();
        let in_phase = design.in_phase(&d.phases["CRUISE"]);
        for (ctx, path) in [
            (&design, "conditions.orbit.table"),
            (&in_phase, "phases.CRUISE.orbit.table"),
        ] {
            let mut m = MissingInputs::new();
            assert!(ctx.trajectory(&mut m).is_none());
            let m = m.into_vec();
            assert_eq!(m.len(), 1, "{m:?}");
            assert_eq!(m[0].path, path);
            assert!(m[0].reason.contains(reason), "{}", m[0].reason);
        }
    }
}

/// ケプラー要素が要る解析は、軌道の `source` を対象にした理由つきの不足入力（対象外）。
#[test]
fn kepler_only_analyses_report_not_applicable() {
    let d = with_table();
    let resolved = fune_model::resolve(&d);
    let ctx = Context::new(&d, &resolved, None).unwrap();
    for err in [
        orbit::eclipse_season(&ctx).unwrap_err(),
        orbit::decay(&ctx).unwrap_err(),
        orbit::sun_distance(&ctx).unwrap_err(),
    ] {
        let m = err.into_vec();
        assert!(
            m.iter().any(|x| x.path == "conditions.orbit.source"
                && x.reason.contains("Not applicable")
                && x.reason.contains("table")),
            "{m:?}"
        );
    }
}

/// 惑星間遷移のマヌーバ（地球 → `body`）。
fn dated_transfer(id: &str, body: CentralBodyKind, dates: (&str, &str)) -> Maneuver {
    Maneuver {
        id: id.into(),
        label: None,
        category: ManeuverCategory::Insertion,
        method: ManeuverMethod::Impulsive,
        thruster: None,
        after: None,
        via_altitude: None,
        delta_v: None,
        target: ManeuverTarget {
            body: Some(body),
            ..ManeuverTarget::default()
        },
        constraints: ManeuverConstraints::default(),
        transfer: Some(ManeuverTransfer {
            departure: Some(dates.0.to_owned()),
            arrival: Some(dates.1.to_owned()),
            departure_by: None,
            flybys: Vec::new(),
        }),
    }
}

/// 設計の軌道が表のとき、巡航のフェーズの出発の天体は表の中心天体。表を選んでいない・無いなら、地球とみなさず
/// 設計の `table` の欄を指す不足入力にし、天体の組の検査もしない。前のマヌーバが中心天体を替えていれば、表は要らない。
#[test]
fn a_transfer_needs_the_table_that_gives_its_departure_body() {
    let to_mars = ("2028-12-10T00:00:00Z", "2029-09-25T00:00:00Z");
    let with = |id: Option<&str>| {
        let mut d = with_table();
        d.conditions.orbit = Some(table_orbit(id));
        d.maneuvers.clear();
        d.maneuvers.insert(
            "M2".into(),
            dated_transfer("M2", CentralBodyKind::Mars, to_mars),
        );
        d.phases.insert(
            "CRUISE".into(),
            Phase {
                id: "CRUISE".into(),
                orbit: Some(OrbitSettings {
                    source: Some(OrbitSource::Transfer),
                    maneuver: Some("M2".to_owned()),
                    ..OrbitSettings::default()
                }),
                ..Phase::default()
            },
        );
        d
    };
    let cruise = |d: &Design| {
        let resolved = fune_model::resolve(d);
        let ctx = Context::new(d, &resolved, None).unwrap();
        let mut m = MissingInputs::new();
        let orbit = ctx.in_phase(&d.phases["CRUISE"]).trajectory(&mut m);
        orbit.map(|t| t.central()).ok_or_else(|| m.into_vec())
    };
    assert_eq!(cruise(&with(Some("LEO"))), Ok(CentralBody::Sun));
    for (id, reason) in [
        (None, "Table of states"),
        (Some("NOPE"), "NOPE cannot be read"),
    ] {
        let mut d = with(id);
        assert_eq!(maneuver_dates::central_before(&d, &d.maneuvers["M2"]), None);
        let m = cruise(&d).unwrap_err();
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!(m[0].path, "conditions.orbit.table");
        assert!(m[0].reason.contains(reason), "{}", m[0].reason);

        // 地球とみなせば「地球 → 地球」の誤りになる遷移も、出発の天体が分からないあいだは誤りにしない
        let to_earth = dated_transfer("M2", CentralBodyKind::Earth, to_mars);
        d.maneuvers.insert("M2".into(), to_earth);
        assert!(maneuver_dates::check(&d).is_empty());

        // 前のマヌーバが火星に着けば、出発の天体は火星に決まる
        let first = dated_transfer("M1", CentralBodyKind::Mars, to_mars);
        d.maneuvers.insert("M1".into(), first);
        let back = ("2031-01-15T00:00:00Z", "2031-09-30T00:00:00Z");
        let second = dated_transfer("M2", CentralBodyKind::Earth, back);
        d.maneuvers.insert("M2".into(), second);
        assert_eq!(cruise(&d), Ok(CentralBody::Sun));
    }
}
