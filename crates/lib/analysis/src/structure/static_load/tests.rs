//! `structure.static_load` のテスト（手計算との比較）。

use super::*;

fn item(id: &str, mass: f64, mount: &str, h: Option<f64>) -> StaticLoadItem {
    StaticLoadItem {
        id: id.to_owned(),
        mass: Qty::from_raw(mass),
        count: 1,
        mount: Some(mount.to_owned()),
        cg_height: h.map(Qty::from_raw),
    }
}

/// RW 0.6 kg を PANEL（0.4 kg）に付け、PANEL を FRAME に付ける。機軸 7 g、横 3 g。
/// PANEL の取付部: 0.6 kg × 9.80665 × 7 = 41.19 N。FRAME の取付部: 1.0 kg → 68.65 N、
/// 横 29.42 N、モーメント 1.0·9.80665·3·0.05 = 1.471 N·m。
#[test]
fn hand_calculated_tree() {
    let input = StaticLoadInput {
        items: vec![
            item("RW", 0.6, "PANEL", Some(0.02)),
            item("PANEL", 0.4, "FRAME", Some(0.05)),
        ],
        cases: vec![
            StaticLoadCase {
                id: "a".to_owned(),
                label: "axial".to_owned(),
                axial: 7.0,
                lateral: 1.0,
            },
            StaticLoadCase {
                id: "l".to_owned(),
                label: "lateral".to_owned(),
                axial: 2.0,
                lateral: 3.0,
            },
        ],
        interfaces: vec![StaticLoadInterface {
            mount: Some("FRAME".to_owned()),
            allowable_axial: Some(Qty::from_raw(200.0)),
            allowable_lateral: None,
            allowable_moment: Some(Qty::from_raw(1.0)),
            ..StaticLoadInterface::default()
        }],
        safety_factor: None,
        safety_factor_ultimate: None,
    };
    let out = StaticLoad::run(&input).unwrap();
    let frame = out.mounts.iter().find(|m| m.mount == "FRAME").unwrap();
    let panel = out.mounts.iter().find(|m| m.mount == "PANEL").unwrap();
    assert!((panel.axial.value() - 0.6 * G0 * 7.0).abs() < 1e-9);
    assert!((frame.carried_mass.value() - 1.0).abs() < 1e-12);
    assert!((frame.axial.value() - G0 * 7.0).abs() < 1e-9);
    assert!((frame.lateral.value() - G0 * 3.0).abs() < 1e-9);
    assert!((frame.moment.value() - G0 * 3.0 * 0.05).abs() < 1e-9);
    let ms_ax = 200.0 / (1.25 * G0 * 7.0) - 1.0;
    assert!((frame.margin_axial.unwrap().value() - ms_ax).abs() < 1e-9);
    // モーメントは 1.471 N·m × 1.25 > 1 N·m で負の余裕
    assert!(frame.margin_moment.unwrap().value() < 0.0);
    assert_eq!(frame.min_margin, frame.margin_moment);
    assert_eq!(out.safety_factor, DEFAULT_SAFETY_FACTOR);
    assert_eq!(out.checks.len(), 1);
    assert_eq!(out.checks[0].verdict, Verdict::Violation);
}

#[test]
fn missing_moment_arm_requires_input_for_a_loaded_interface() {
    let mut input = StaticLoadInput {
        items: vec![item("CHILD", 2.0, "PANEL", None)],
        cases: vec![StaticLoadCase::launch(None, 2.0, 3.0)],
        interfaces: vec![StaticLoadInterface {
            mount: Some("PANEL".to_owned()),
            allowable_axial: Some(Qty::from_raw(100.0)),
            allowable_lateral: Some(Qty::from_raw(100.0)),
            allowable_moment: Some(Qty::from_raw(10.0)),
            ..StaticLoadInterface::default()
        }],
        safety_factor: None,
        safety_factor_ultimate: None,
    };
    let missing_arm = |input: &StaticLoadInput| {
        assert!(
            matches!(StaticLoad::run(input), Err(AnalysisError::InvalidInput(msg))
            if msg.contains("PANEL") && msg.contains("CHILD") && msg.contains("cg_height"))
        );
    };
    missing_arm(&input);
    input.interfaces[0].part = Some("CHILD".to_owned());
    input.interfaces[0].ultimate_moment = input.interfaces[0].allowable_moment.take();
    missing_arm(&input);

    // 横荷重 2 kg × 3 g₀ の腕が 0.2 m なら、終局の余裕は 10 / (1.4 × 2 × 3 g₀ × 0.2) − 1。
    input.items[0].cg_height = Some(Qty::from_raw(0.2));
    let out = StaticLoad::run(&input).unwrap();
    let row = out.mounts.iter().find(|m| m.part.is_some()).unwrap();
    let moment = 2.0 * 3.0 * G0 * 0.2;
    assert!((row.moment.value() - moment).abs() < 1e-9);
    assert!((row.margin_moment.unwrap().value() - (10.0 / (1.4 * moment) - 1.0)).abs() < 1e-9);
    assert_eq!(row.verdict, Some(Verdict::Violation));

    input.items[0].cg_height = Some(Qty::from_raw(0.0));
    assert_eq!(
        StaticLoad::run(&input).unwrap().checks[0].verdict,
        Verdict::Ok
    );
    input.items[0].cg_height = None;
    input.items[0].count = 0;
    assert!(StaticLoad::run(&input).is_ok());
    input.items[0].count = 1;
    input.cases[0].lateral = 0.0;
    assert!(StaticLoad::run(&input).is_ok());
}

#[test]
fn mount_cycle_is_rejected() {
    let input = StaticLoadInput {
        items: vec![item("A", 1.0, "B", None), item("B", 1.0, "A", None)],
        cases: vec![StaticLoadCase {
            id: "a".to_owned(),
            label: String::new(),
            axial: 1.0,
            lateral: 1.0,
        }],
        interfaces: vec![],
        safety_factor: None,
        safety_factor_ultimate: None,
    };
    assert!(StaticLoad::run(&input).is_err());
}

/// 横の荷重倍数が 0 なら横荷重は 0 で、MS は無限大なので数を出さない（None。JSON は null で、TS の型と合う）。
/// 機軸は 50 N / (1.25 × 1 kg × 9.80665 × 2) − 1 = 1.0394。
#[test]
fn zero_load_has_no_margin() {
    let mut input = StaticLoadInput {
        items: vec![StaticLoadItem {
            mount: None,
            ..item("A", 1.0, "X", None)
        }],
        cases: vec![StaticLoadCase {
            id: "a".to_owned(),
            label: String::new(),
            axial: 2.0,
            lateral: 0.0,
        }],
        interfaces: vec![StaticLoadInterface {
            mount: None,
            allowable_axial: Some(Qty::from_raw(50.0)),
            allowable_lateral: Some(Qty::from_raw(10.0)),
            allowable_moment: None,
            ..StaticLoadInterface::default()
        }],
        safety_factor: None,
        safety_factor_ultimate: None,
    };
    let out = StaticLoad::run(&input).unwrap();
    let lv = &out.mounts[0];
    assert_eq!(lv.margin_lateral, None);
    let ax = lv.margin_axial.unwrap().value();
    assert!((ax - (50.0 / (1.25 * G0 * 2.0) - 1.0)).abs() < 1e-12);
    assert_eq!(lv.min_margin, lv.margin_axial);
    assert_eq!(lv.verdict, Some(Verdict::Ok));
    let json = serde_json::to_value(lv).unwrap();
    assert!(json["margin_lateral"].is_null());

    input.cases[0].axial = 0.0;
    let out = StaticLoad::run(&input).unwrap();
    assert_eq!(out.checks[0].verdict, Verdict::Ok);
    assert_eq!(out.checks[0].margin, None);
    assert_eq!(
        out.checks[0].message,
        "Zero load for all supplied allowable values"
    );
}

fn simple_input() -> StaticLoadInput {
    StaticLoadInput {
        items: vec![item("A", 1.0, "FRAME", Some(0.05))],
        cases: vec![StaticLoadCase::launch(None, 5.0, 2.0)],
        interfaces: vec![StaticLoadInterface {
            mount: Some("FRAME".to_owned()),
            allowable_axial: Some(Qty::from_raw(200.0)),
            ..StaticLoadInterface::default()
        }],
        safety_factor: None,
        safety_factor_ultimate: None,
    }
}

/// 荷重倍数が NaN・無限大なら、`max` に飲まれて 0 の荷重で ok にならず、入力エラー。
#[test]
fn a_non_finite_load_factor_is_rejected() {
    for (ax, lat) in [(f64::NAN, 2.0), (5.0, f64::NAN), (f64::INFINITY, 1.0)] {
        let mut input = simple_input();
        input.cases = vec![StaticLoadCase::launch(None, ax, lat)];
        assert!(
            matches!(StaticLoad::run(&input), Err(AnalysisError::InvalidInput(_))),
            "{ax} {lat}"
        );
    }
}

/// 部品の ID が重複すると、質量が二重に数えられるので入力エラー。
#[test]
fn duplicate_item_ids_are_rejected() {
    let mut input = simple_input();
    input.items.push(item("A", 1.0, "FRAME", Some(0.05)));
    assert!(matches!(
        StaticLoad::run(&input),
        Err(AnalysisError::InvalidInput(_))
    ));
}

/// 取付先にも部品にも結びつかない許容値は、黙って無視せず入力エラー。
#[test]
fn an_interface_that_matches_nothing_is_rejected() {
    let mut input = simple_input();
    input.interfaces[0].mount = Some("FRAMEE".to_owned());
    let err = StaticLoad::run(&input).unwrap_err().to_string();
    assert!(err.contains("FRAMEE"), "{err}");
    let mut input = simple_input();
    input.interfaces[0].part = Some("NOPE".to_owned());
    assert!(matches!(
        StaticLoad::run(&input),
        Err(AnalysisError::InvalidInput(_))
    ));
}

/// 重心の高さが NaN だと、モーメントが NaN になって余裕の最小から外れるので入力エラー。
#[test]
fn a_non_finite_cg_height_is_rejected() {
    let mut input = simple_input();
    input.items[0].cg_height = Some(Qty::from_raw(f64::NAN));
    input.interfaces[0].allowable_moment = Some(Qty::from_raw(10.0));
    assert!(matches!(
        StaticLoad::run(&input),
        Err(AnalysisError::InvalidInput(_))
    ));
}

/// 部品の ID が `LV` でも、打ち上げ機への取付と取り違えない（取付先は部品の ID と打ち上げ機で別の型）。
/// 質量 2 kg の `LV` が打ち上げ機に付き、1 kg の `B` がその `LV` に付く: `LV` の部品の接点は 1 kg、打ち上げ機の接点は 3 kg。
#[test]
fn a_part_named_lv_is_not_the_launch_vehicle() {
    let part = |id: &str, kg: f64, mount: Option<&str>| StaticLoadItem {
        mount: mount.map(str::to_owned),
        ..item(id, kg, "X", None)
    };
    let input = StaticLoadInput {
        items: vec![part("LV", 2.0, None), part("B", 1.0, Some("LV"))],
        cases: vec![StaticLoadCase {
            id: "a".to_owned(),
            label: String::new(),
            axial: 2.0,
            lateral: 0.0,
        }],
        interfaces: vec![],
        safety_factor: None,
        safety_factor_ultimate: None,
    };
    let out = StaticLoad::run(&input).unwrap();
    let carried: Vec<f64> = out.mounts.iter().map(|m| m.carried_mass.value()).collect();
    // 部品 `LV` に付く `B`（1 kg）と、打ち上げ機に付く `LV`（2 + 1 kg）の 2 行
    assert_eq!(out.mounts.len(), 2);
    assert!(
        carried.contains(&1.0) && carried.contains(&3.0),
        "{carried:?}"
    );
}
