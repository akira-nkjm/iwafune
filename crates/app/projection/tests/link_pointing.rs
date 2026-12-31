//! 地上局を追う関節に載せたアンテナの指向損失（#862）: 書いた損失が勝ち、書かなければ関節に残るずれから求め、
//! `comm.link_budget` と `comm.data_throughput` が同じ値を使う。ずれの計算そのものは sat-analysis のテストが確かめる。

use fune_model::Design;
use fune_model::design::JointLaw;
use fune_model::id::Id;
use fune_projection::Context;
use fune_projection::dispatch::project_json;
use fune_store::FileSet;
use fune_store::read::design_of;
use sat_analysis::comm::{LinkBudget, LinkBudgetInput};
use sat_analysis::spec::{Analysis, Check, Verdict};
use serde_json::Value;
use std::path::Path;

/// `MISSION`（+Z が地心）で地面を向くアンテナ。2 つ目の軸が無いので、軌道面の外の局へのずれが残る。
const ANT: &str = r#"kind = "antenna"

[mount]
on = "BUS_FRAME"

[pose]
position = { x = 0.0, y = 0.0, z = 0.2, unit = "m" }

[joint]
axis  = { x = 0.0, y = 1.0, z = 0.0 }
law   = "station_tracking"
track = { x = 0.0, y = 0.0, z = 1.0 }

[attr]
antenna_gain = { value = 12.0, unit = "dBi" }
beamwidth    = { value = 60.0, unit = "deg" }
boresight    = { x = 0.0, y = 0.0, z = 1.0 }
"#;

/// S 帯の下りがアンテナ `ANT` を使い、指向損失を書かないデモ。
fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let mut d = fune_store::load(&root)
        .expect("the demo should load")
        .design;
    let mut set = FileSet::new();
    set.insert("fune.toml", "[project]\nname = \"t\"\n");
    set.insert("parts/ANT.toml", ANT);
    let part = design_of(&set).parts.get("ANT").unwrap().clone();
    d.parts.insert(Id::new("ANT"), part);
    let link = s_down(&mut d);
    link.antenna = Some("ANT".to_owned());
    link.pointing_loss = None;
    d
}

fn s_down(d: &mut Design) -> &mut fune_model::design::CommLinkSettings {
    let comm = d.analysis.comm.as_mut().unwrap();
    comm.links.get_mut("s_down").unwrap()
}

fn input(d: &Design, id: &str, case: Option<&str>) -> Value {
    let resolved = fune_model::resolve(d);
    let ctx = Context::new(d, &resolved, case).unwrap();
    project_json(id, &ctx).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// `s_down` の指向損失 [dB] と、その出どころの判定。
fn pointing(d: &Design, case: Option<&str>) -> (Option<f64>, Option<Check>) {
    let input: LinkBudgetInput =
        serde_json::from_value(input(d, "comm.link_budget", case)).unwrap();
    let link = input.links.iter().find(|l| l.name == "s_down").unwrap();
    let loss = link.rf.pointing_loss_db.map(|l| l.value());
    let checks = LinkBudget::run(&input).unwrap().checks;
    let mut found = checks
        .into_iter()
        .filter(|c| c.key.starts_with("pointing:"));
    let check = found.next();
    assert!(found.next().is_none(), "only s_down uses the antenna");
    (loss, check)
}

const CASE: Option<&str> = Some("hot_imaging");

#[test]
fn the_error_that_one_axis_leaves_becomes_the_pointing_loss_of_both_analyses() {
    let d = demo();
    let (loss, check) = pointing(&d, CASE);
    let loss = loss.unwrap();
    // 局は軌道面から離れて見えるので 0 ではなく、地球の縁の角度（高度 550 km で 67°）と半値全幅 60° の損失を超えない
    assert!(
        loss > 0.1 && loss < 12.0 * (67.0_f64 / 60.0).powi(2),
        "{loss}"
    );
    let check = check.unwrap();
    assert_eq!(check.key, "pointing:s_down@TOKYO_GS");
    assert!(check.message.contains("ANT"), "{}", check.message);
    let throughput = input(&d, "comm.data_throughput", CASE);
    let rf = &throughput["station_links"][0]["link"]["rf"];
    assert_eq!(rf["pointing_loss_db"].as_f64(), Some(loss));
    assert_eq!(throughput["pointing"][0]["result"]["kind"], "derived");
}

/// 書いた指向損失はそのまま使い、固定の関節と、関節に載っていないアンテナでは求めない。
#[test]
fn a_written_loss_wins_and_other_laws_derive_nothing() {
    let mut d = demo();
    s_down(&mut d).pointing_loss = Some(fune_model::value::Quantity::new(1.0, "dB"));
    let (loss, check) = pointing(&d, CASE);
    assert!((loss.unwrap() - 1.0).abs() < 1e-9 && check.is_none());

    let mut d = demo();
    let joint = d.parts.get_mut("ANT").unwrap().joint.as_mut().unwrap();
    joint.law = JointLaw::Fixed;
    joint.track = None;
    assert!(matches!(pointing(&d, CASE), (None, None)));
    let json = input(&d, "comm.link_budget", CASE);
    assert!(json.get("pointing").is_none());
}

/// ビーム幅が無い、またはケースに姿勢則が無いときは、損失を 0 のままにして警告で伝える（回線の計算は止めない）。
#[test]
fn what_is_missing_is_a_warning() {
    let mut d = demo();
    let part = d.parts.get_mut("ANT").unwrap();
    part.attr.retain(|key, _| key.as_str() != "beamwidth");
    for (d, case, word) in [(&d, CASE, "beamwidth"), (&demo(), None, "attitude law")] {
        let (loss, check) = pointing(d, case);
        assert_eq!(loss, None);
        let check = check.unwrap();
        assert_eq!(check.verdict, Verdict::Warning);
        assert!(check.message.contains(word), "{}", check.message);
    }
}
