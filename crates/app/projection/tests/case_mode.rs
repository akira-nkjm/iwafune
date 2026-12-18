//! ケースのモードと、モードごとの姿勢則の読み方（#697）: 存在しないモードを「モード未指定」にしない。
//! 電力収支は、選んだケースと無関係なモードの不完全な姿勢則で失敗しない（並び・基本のモードが使うモードは読む）。

use fune_model::Design;
use fune_model::design::{AttitudeLawKind, AttitudeLawSetting};
use fune_projection::{Context, ProjectionError, project_json};
use std::path::Path;

fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

fn missing(d: &Design, id: &str, case: Option<&str>) -> Result<(), Vec<String>> {
    let resolved = fune_model::resolve(d);
    let ctx = Context::new(d, &resolved, case).unwrap();
    match project_json(id, &ctx) {
        Ok(_) => Ok(()),
        Err(ProjectionError::Missing(m)) => Err(m.into_vec().into_iter().map(|x| x.path).collect()),
        Err(e) => panic!("{e}"),
    }
}

/// 向け先の無い天体指向（不完全な姿勢則）。
fn incomplete() -> AttitudeLawSetting {
    AttitudeLawSetting {
        law: AttitudeLawKind::BodyPointing,
        target: None,
        axis: None,
        secondary: None,
        along_track: None,
        secondary_reference: None,
        secondary_target: None,
        orientation: None,
    }
}

#[test]
fn a_case_naming_a_missing_mode_is_a_missing_input_for_every_analysis() {
    let mut d = demo();
    d.cases.get_mut("hot_imaging").unwrap().mode = Some("DELETED".into());
    for id in [
        "power.energy_balance",
        "power.orbit_generation",
        "aocs.rw_unloading",
    ] {
        let r = missing(&d, id, Some("hot_imaging"));
        assert!(
            r.as_ref()
                .is_err_and(|p| p.iter().any(|p| p == "cases.hot_imaging.mode")),
            "{id}: {r:?}"
        );
    }
}

/// 解析の入力を作る公開関数を直接呼んでも（`project_json` を通さなくても）、存在しないモードは不足入力になり、
/// 姿勢則が 1 つだけでも「モード未指定」の入力を返さない。
#[test]
fn sizing_called_directly_rejects_a_case_naming_a_missing_mode() {
    let mut d = demo();
    d.cases.get_mut("hot_imaging").unwrap().mode = Some("DELETED".into());
    let resolved = fune_model::resolve(&d);
    let ctx = Context::new(&d, &resolved, Some("hot_imaging")).unwrap();
    let paths: Vec<String> = fune_projection::power::sizing(&ctx)
        .expect_err("a missing mode")
        .into_vec()
        .into_iter()
        .map(|m| m.path)
        .collect();
    assert!(
        paths.iter().any(|p| p == "cases.hot_imaging.mode"),
        "{paths:?}"
    );
}

/// 選んだケースのモード（NOMINAL）と無関係な SAFE の不完全な姿勢則では、電力収支は失敗しない。
/// ケースを選ばなければ全モードを読むので、SAFE の欄が不足入力になる。並びが使うモード（MISSION）の不備はケースを選んでも拾う。
#[test]
fn an_unrelated_mode_law_does_not_fail_the_energy_balance() {
    let mut d = demo();
    d.analysis
        .aocs
        .as_mut()
        .unwrap()
        .law
        .insert("SAFE".into(), incomplete());
    assert_eq!(
        missing(&d, "power.energy_balance", Some("eclipse_worst")),
        Ok(())
    );
    let all = missing(&d, "power.energy_balance", None).unwrap_err();
    assert!(
        all.iter().any(|p| p == "analysis.aocs.law.SAFE.target"),
        "{all:?}"
    );
    // 並びが使う MISSION の不備は、NOMINAL のケースでも拾う
    let mut d = demo();
    d.analysis
        .aocs
        .as_mut()
        .unwrap()
        .law
        .insert("MISSION".into(), incomplete());
    let r = missing(&d, "power.energy_balance", Some("eclipse_worst")).unwrap_err();
    assert!(r.iter().any(|p| p.contains("MISSION")), "{r:?}");
}

/// `active_sequence` が存在しない並びを指すとき、空の並びにせず、その欄を名指しした不足入力にする。
#[test]
fn an_active_sequence_that_does_not_exist_is_a_missing_input() {
    let mut d = demo();
    d.analysis.power.as_mut().unwrap().active_sequence = Some("typo".into());
    let r = missing(&d, "power.energy_balance", Some("eclipse_worst")).unwrap_err();
    assert!(
        r.iter().any(|p| p == "analysis.power.active_sequence"),
        "{r:?}"
    );
}

/// 噴射のモード（SAFE）は、ケースが別のモード（NOMINAL）を選んでも、推力の電力収支のために姿勢則を読む
/// （絞り込みで落とすと、噴射中の発電を主の時系列の姿勢で求めてしまう）。
#[test]
fn the_burn_mode_law_is_read_for_the_thrust_balance_under_another_case_mode() {
    let mut d = demo();
    let id = d.maneuvers.keys().next().unwrap().clone();
    let mv = d.maneuvers.get_mut(&id).unwrap();
    mv.method = fune_model::design::ManeuverMethod::Propagated;
    mv.constraints.mode = Some("SAFE".into());
    d.analysis
        .aocs
        .as_mut()
        .unwrap()
        .law
        .insert("SAFE".into(), incomplete());
    let r = missing(&d, "power.thrust_balance", Some("eclipse_worst")).unwrap_err();
    assert!(
        r.iter().any(|p| p == "analysis.aocs.law.SAFE.target"),
        "{r:?}"
    );
    // 通常の電力収支は、噴射のモードの姿勢則で止まらない
    assert_eq!(
        missing(&d, "power.energy_balance", Some("eclipse_worst")),
        Ok(())
    );
}
