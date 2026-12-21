//! 文脈の読み方（#697）: 形態の選択に使った欄の記録・地上局の不足の集め方・フェーズの未定義の形態・書かれた面積の読めなさ・
//! 軌道ビューの区間の不足入力・最も厳しい回線余裕。デモの設計をコードで書き換える（デモのデータは変えない）。

use fune_model::design::PropagatorKind;
use fune_model::path::SettingPath;
use fune_model::value::Quantity;
use fune_model::{Design, Resolved, Target};
use fune_projection::{
    Context, MissingInputs, ProjectionError, PropagationLog, ReadLog, orbit_view, project_json,
};
use sat_astro::force::{ForceTerm, LeftOutReason};
use std::path::Path;

fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

fn missing(d: &Design, id: &str, case: Option<&str>) -> Result<serde_json::Value, Vec<String>> {
    let resolved: Resolved = fune_model::resolve(d);
    let ctx = Context::new(d, &resolved, case).unwrap();
    project_json(id, &ctx).map_err(|e| match e {
        ProjectionError::Missing(m) => m.into_vec().into_iter().map(|x| x.path).collect(),
        other => panic!("{other}"),
    })
}

/// 形態の選択に使った欄（打ち上げ条件・フェーズ）を、読んだものとして記録する。
#[test]
fn the_fields_that_chose_the_configuration_are_recorded_as_reads() {
    let d = demo();
    let resolved: Resolved = fune_model::resolve(&d);
    let log = ReadLog::new();
    let ctx = Context::new(&d, &resolved, None)
        .unwrap()
        .with_reads(Some(&log));
    let _ = project_json("structure.static_load", &ctx);
    let reads = log.into_targets();
    let launch: Target = SettingPath::conditions(&["launch", "configuration"]).into();
    assert!(reads.contains(&launch), "{reads:?}");
    // フェーズに切り替えた文脈は、フェーズの `configuration` を読む
    let log = ReadLog::new();
    let ctx = Context::new(&d, &resolved, None)
        .unwrap()
        .with_reads(Some(&log));
    let leop = d.phases.get("LEOP").unwrap();
    let _ = ctx.in_phase(leop);
    let reads = log.into_targets();
    assert!(
        reads.contains(&Target::phase("LEOP", Some("configuration"))),
        "{reads:?}"
    );
}

/// 地上局の緯度も経度も無いとき、同じ実行で両方の不足を返す（緯度を補ってから経度が出る、にしない）。
#[test]
fn a_station_without_latitude_and_longitude_misses_both_in_one_run() {
    let mut d = demo();
    let g = d.conditions.ground.get_mut("TOKYO_GS").unwrap();
    g.latitude = None;
    g.longitude = None;
    let paths = missing(&d, "comm.link_budget", Some("hot_imaging")).unwrap_err();
    for key in ["latitude", "longitude"] {
        let want = format!("conditions.ground.TOKYO_GS.{key}");
        assert!(paths.contains(&want), "{want}: {paths:?}");
    }
}

/// フェーズが指す形態が未定義なら、区間ごとに切り替える解析も不足入力にする（ケースのフェーズだけが見られていた）。
#[test]
fn a_phase_naming_an_undefined_configuration_is_missing_in_the_per_phase_analyses() {
    let mut d = demo();
    d.phases.get_mut("NOMINAL_OPS").unwrap().configuration = Some("GONE".into());
    let paths = missing(&d, "orbit.geometry", None).unwrap_err();
    assert!(
        paths.contains(&"phases.NOMINAL_OPS.configuration".to_owned()),
        "{paths:?}"
    );
}

/// 書かれた面積（`[decay]` の抗力の面積・`analysis.aocs.srp_area`）が読めないとき、部品の箱や抗力の面積へ黙って替えず、
/// その力を外す（理由は面積なし）。
#[test]
fn an_unreadable_written_area_leaves_the_force_out() {
    let numerical = |mut d: Design| {
        d.conditions.orbit.as_mut().unwrap().propagator = Some(PropagatorKind::Numerical);
        d
    };
    let recorded = |d: &Design| {
        let resolved: Resolved = fune_model::resolve(d);
        let log = PropagationLog::new();
        let ctx = Context::bare(d, &resolved).with_propagation(Some(&log));
        ctx.case_trajectory(&mut MissingInputs::new())
            .expect("orbit");
        match log.report() {
            Some(fune_projection::PropagationReport::Numerical {
                forces, left_out, ..
            }) => (forces, left_out),
            other => panic!("{other:?}"),
        }
    };
    let mut d = numerical(demo());
    d.analysis
        .aocs
        .get_or_insert_with(Default::default)
        .srp_area = Some(Quantity::new(1.0, "kg"));
    let (forces, left_out) = recorded(&d);
    assert!(forces.srp.is_none() && forces.drag.is_some());
    assert_eq!(left_out.len(), 1, "{left_out:?}");
    assert_eq!(left_out[0].term, ForceTerm::SolarRadiationPressure);
    assert_eq!(left_out[0].reason, LeftOutReason::NoSrpArea);
    let mut d = numerical(demo());
    d.conditions
        .orbit
        .as_mut()
        .unwrap()
        .decay
        .get_or_insert_with(Default::default)
        .drag_area = Some(Quantity::new(1.0, "kg"));
    let (forces, left_out) = recorded(&d);
    assert!(forces.drag.is_none());
    assert!(
        left_out
            .iter()
            .any(|l| l.term == ForceTerm::Drag && l.reason == LeftOutReason::NoDragArea)
    );
}

/// 軌道ビューの区間は、軌道を作れても、記録された不足入力（期間の次元違い）を捨てない。
#[test]
fn an_orbit_view_leg_keeps_the_missing_inputs_recorded_while_the_orbit_is_built() {
    let mut d = demo();
    d.phases.get_mut("LEOP").unwrap().duration = Some(Quantity::new(1.0, "kg"));
    let resolved: Resolved = fune_model::resolve(&d);
    let ctx = Context::new(&d, &resolved, None).unwrap();
    let legs = orbit_view::legs(&ctx);
    let leop = legs
        .iter()
        .find(|l| l.phase.as_deref() == Some("LEOP"))
        .unwrap();
    assert!(leop.orbit.is_ok());
    let paths: Vec<String> = leop
        .missing
        .clone()
        .into_vec()
        .into_iter()
        .map(|m| m.path)
        .collect();
    assert_eq!(paths, ["phases.LEOP.duration"]);
}

/// 要求の無い局は解析の既定（3 dB）で要求する: 局 A にだけ 1 dB の要求があっても、局 B の既定の 3 dB が最も厳しい。
#[test]
fn the_tightest_margin_counts_the_default_of_a_station_without_a_requirement() {
    use fune_model::design::Requirement;
    use serde_json::json;
    let mut d = demo();
    for id in ["R_LINK_MARGIN", "R_LINK_S"] {
        d.requirements.remove(id);
    }
    let margin = |db: f64| -> Requirement {
        serde_json::from_value(json!({
            "id": "R_ONE", "statement": "s", "quantity": "Dimensionless",
            "constraint": {"kind": "at_least", "value": {"value": db, "unit": "dB"}},
            "verify": {"analysis": "comm.link_budget", "check": "margin:s_down@TOKYO_GS"}
        }))
        .unwrap()
    };
    let other = d.conditions.ground.get("TOKYO_GS").unwrap().clone();
    d.conditions.ground.insert("OTHER_GS".into(), other);
    d.analysis.comm.as_mut().unwrap().stations = vec!["TOKYO_GS".into(), "OTHER_GS".into()];
    let required = |d: &Design| {
        missing(d, "comm.data_throughput", Some("hot_imaging")).expect("input")["required_margin_db"]
            .as_f64()
    };
    // 局 A（TOKYO_GS）にだけ 1 dB: B は要求が無く既定の 3 dB で、厳しい方の 3 dB
    d.requirements.insert("R_ONE".into(), margin(1.0));
    assert_eq!(required(&d), Some(3.0));
    // 局 A に 6 dB なら 6 dB
    d.requirements.insert("R_ONE".into(), margin(6.0));
    assert_eq!(required(&d), Some(6.0));
    // どの局にも要求が無ければ、入力は空のまま（解析の既定に任せる）
    d.requirements.remove("R_ONE");
    assert_eq!(required(&d), None);
}
