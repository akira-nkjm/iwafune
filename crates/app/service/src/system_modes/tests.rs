//! 系ごとのモードの見方の値と判定。
use super::*;
use fune_model::design::{Allocation, AttitudeLawKind, Part};
use fune_model::value::{Authored, Quantity, Scalar, Value};
use sat_analysis::spec::{System, Verdict};

/// 電力の上限（`verify.budget = "power"` の要求 `R_POWER` の値）を書き換える。上限は要求が持つ。
fn set_power_limit(design: &mut fune_model::Design, watts: f64) {
    let r = design
        .requirements
        .values_mut()
        .find(|r| r.id.as_str() == "R_POWER")
        .unwrap();
    r.constraint.value = Some(Quantity::new(watts, "W"));
}

fn snapshot() -> Snapshot {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let mut design = Workspace::open(root).unwrap().snapshot().unwrap().design;
    let mut part = Part::new("TEST");
    part.count = 2;
    for (key, value, unit) in [
        ("power", 10.0, "W"),
        ("heat_fraction", 0.5, ""),
        ("hk_rate", 100.0, "bit/s"),
        ("mission_rate", 400.0, "bit/s"),
    ] {
        let scalar = Scalar::new(value, unit);
        let value = if key == "heat_fraction" {
            Value::Scalar(scalar)
        } else {
            Value::ByState(
                [
                    ("on".into(), Authored::bare(scalar)),
                    ("off".into(), Authored::bare(Scalar::new(0.0, unit))),
                ]
                .into(),
            )
        };
        part.attr.insert(key.into(), Authored::bare(value));
    }
    design.parts = [(part.id.clone(), part)].into();
    let mode = serde_json::from_value::<fune_model::design::Mode>(serde_json::json!({
        "id": "TEST", "states": {"TEST": {"state":"on"}},
        "eclipse": {"TEST": {"state":"off"}}
    }))
    .unwrap();
    design.modes = [(mode.id.clone(), mode)].into();
    design.budget.policy = Default::default();
    design.budget.allocation.power = Some(Allocation {
        limit: None,
        system_margin: 0.2,
        alloc: Default::default(),
    });
    set_power_limit(&mut design, 100.0);
    design.analysis.thermal =
        Some(serde_json::from_value(serde_json::json!({"nodes":{"node":["TEST"]}})).unwrap());
    design.analysis.aocs.as_mut().unwrap().law = [(
        "TEST".into(),
        serde_json::from_value(serde_json::json!({"law":"sun_pointing"})).unwrap(),
    )]
    .into();
    Snapshot::of(design, Default::default())
}

#[test]
fn dto_values_and_budget_are_hand_checkable() {
    let s = snapshot();
    let power = system_modes_of(&s, System::Power).unwrap();
    let sun = &power.modes[0].sunlit;
    let eclipse = &power.modes[0].eclipse;
    assert_eq!(sun.parts["TEST"].as_ref().unwrap().si, 20.0);
    assert_eq!(sun.total.as_ref().unwrap().si, 20.0);
    assert_eq!(sun.available.as_ref().unwrap().si, 80.0);
    assert_eq!(sun.margin.as_ref().unwrap().si, 60.0);
    assert_eq!(eclipse.total.as_ref().unwrap().si, 0.0);
    assert_eq!(eclipse.margin.as_ref().unwrap().si, 80.0);
    assert_eq!(sun.verdict, Some(Verdict::Ok));
    assert_eq!(
        sun.total.as_ref().unwrap().display,
        crate::units::quantity_auto(20.0, "Power").display
    );
    let data = system_modes_of(&s, System::Cdh).unwrap();
    assert_eq!(data.modes[0].sunlit.total.as_ref().unwrap().si, 1000.0); // 2 × (100 + 400)
    let heat = system_modes_of(&s, System::Thermal).unwrap();
    assert_eq!(
        heat.modes[0].sunlit.parts["TEST"].as_ref().unwrap().si,
        10.0
    ); // 2 × 10 × 0.5
    assert_eq!(heat.modes[0].eclipse.total.as_ref().unwrap().si, 0.0);
    let aocs = system_modes_of(&s, System::Aocs).unwrap();
    assert_eq!(
        aocs.modes[0].aocs.as_ref().unwrap().attitude.law,
        Some(AttitudeLawKind::SunPointing)
    );
    assert!(aocs.modes[0].sunlit.total.is_none());
    assert!(system_modes_of(&s, System::Structure).is_err());
}

#[test]
fn mode_verdicts_and_missing_states_come_from_rust() {
    let mut s = snapshot();
    set_power_limit(&mut s.design, 10.0);
    let power = system_modes_of(&s, System::Power).unwrap();
    assert_eq!(power.modes[0].sunlit.margin.as_ref().unwrap().si, -12.0);
    assert_eq!(power.modes[0].sunlit.verdict, Some(Verdict::Violation));
    s.design
        .modes
        .values_mut()
        .next()
        .unwrap()
        .states
        .values_mut()
        .next()
        .unwrap()
        .state = "missing".into();
    for system in [System::Cdh, System::Power, System::Thermal] {
        let view = system_modes_of(&s, system).unwrap();
        assert!(view.modes[0].sunlit.parts["TEST"].is_none());
        assert!(view.modes[0].sunlit.total.is_none());
        assert_eq!(view.modes[0].sunlit.verdict, Some(Verdict::Warning));
    }
}

#[test]
fn missing_inputs_do_not_become_zero_or_ok() {
    let mut s = snapshot();
    s.design.analysis.aocs.as_mut().unwrap().law.clear();
    let aocs = system_modes_of(&s, System::Aocs).unwrap();
    assert_eq!(
        aocs.modes[0].aocs.as_ref().unwrap().rw.status,
        crate::dto::AnalysisRunStatus::MissingInputs
    );
    let values = mode_values([("part".into(), None)], "Power", &[]);
    assert!(values.parts["part"].is_none());
    assert!(values.total.is_none());
    assert_eq!(values.verdict, Some(Verdict::Warning));
    let empty = mode_values([], "Power", &[]);
    assert!(empty.total.is_none());
    assert_eq!(empty.verdict, Some(Verdict::Warning));
}

/// 単位が読めないデータレートの部品は、モード表示で 0 にせず値なし（合計なし・Warning）にする。
#[test]
fn unreadable_data_rates_are_not_zero_in_the_mode_view() {
    let mut s = snapshot();
    let part = s.design.parts.values_mut().next().unwrap();
    for key in ["hk_rate", "mission_rate"] {
        part.attr.insert(
            key.into(),
            Authored::bare(Value::Scalar(Scalar::new(100.0, "furlong"))),
        );
    }
    let s = Snapshot::of(s.design, Default::default());
    let data = system_modes_of(&s, System::Cdh).unwrap();
    let sunlit = &data.modes[0].sunlit;
    assert!(sunlit.parts["TEST"].is_none(), "{sunlit:?}");
    assert!(sunlit.total.is_none());
    assert_eq!(sunlit.verdict, Some(Verdict::Warning));
}

/// 読めない単位のレートは、モード表示で 0・正常にならない。部品の値と合計は無し・警告にし、不足入力も返す（CLI の終了判定が使う）。
#[test]
fn an_unreadable_data_rate_is_not_shown_as_zero() {
    let mut design = snapshot().design;
    let part = design.parts.get_mut("TEST").unwrap();
    part.attr.remove("mission_rate");
    part.attr.insert(
        "hk_rate".into(),
        Authored::bare(Value::Scalar(Scalar::new(100.0, "not_a_unit"))),
    );
    let view = system_modes_of(
        &Snapshot::of(design.clone(), Default::default()),
        System::Cdh,
    )
    .unwrap();
    for values in [&view.modes[0].sunlit, &view.modes[0].eclipse] {
        assert!(values.parts["TEST"].is_none());
        assert!(values.total.is_none());
        assert_eq!(values.verdict, Some(Verdict::Warning));
    }
    assert!(view.missing.iter().any(|m| m.path == "TEST.hk_rate"));
    // 記入がない部品は、これまでどおり 0（不足ではない）
    design.parts.get_mut("TEST").unwrap().attr.remove("hk_rate");
    let view = system_modes_of(&Snapshot::of(design, Default::default()), System::Cdh).unwrap();
    assert!(view.missing.is_empty());
}

/// 読めるレートの部品と読めない部品が同じモードにあるとき、合計は部分和にせず無しにする。
#[test]
fn an_unreadable_data_rate_leaves_no_partial_total() {
    let mut design = snapshot().design;
    let mut other = design.parts["TEST"].clone();
    other.id = "TEST2".into();
    other.attr.insert(
        "hk_rate".into(),
        Authored::bare(Value::Scalar(Scalar::new(100.0, "not_a_unit"))),
    );
    design.parts.insert("TEST2".into(), other);
    let mode = serde_json::from_value::<fune_model::design::Mode>(serde_json::json!({
        "id": "TEST", "states": {"TEST": {"state":"on"}, "TEST2": {"state":"on"}},
        "eclipse": {"TEST": {"state":"off"}}
    }))
    .unwrap();
    design.modes = [(mode.id.clone(), mode)].into();
    let view = system_modes_of(&Snapshot::of(design, Default::default()), System::Cdh).unwrap();
    let values = &view.modes[0].sunlit;
    assert!(values.parts["TEST"].is_some());
    assert!(values.parts["TEST2"].is_none());
    assert!(values.total.is_none());
    assert_eq!(values.verdict, Some(Verdict::Warning));
}

/// 電力のモード表示は、表を作る入力の不足（運用モードが無い）を捨てずに返す。
#[test]
fn power_modes_return_missing_inputs() {
    let mut s = snapshot();
    assert!(
        system_modes_of(&s, System::Power)
            .unwrap()
            .missing
            .is_empty()
    );
    s.design.modes.clear();
    let view = system_modes_of(&s, System::Power).unwrap();
    assert!(view.missing.iter().any(|m| m.path.contains("modes")));
}

/// 対応する系は `mode_systems` だけで決まり、対応しない系は同じ一覧で断る。足もとの行は系ごとに service が決める。
#[test]
fn mode_systems_decide_support_and_summary_rows() {
    use crate::dto::{ModeSummaryField as F, ModeSummaryLabel as L};
    let s = snapshot();
    assert_eq!(
        mode_systems(),
        [System::Aocs, System::Cdh, System::Power, System::Thermal]
    );
    for system in [
        System::Comm,
        System::Payload,
        System::Propulsion,
        System::Structure,
    ] {
        assert!(!mode_systems().contains(&system));
        let error = system_modes_of(&s, system).unwrap_err();
        assert!(error.to_string().contains("no mode view"), "{error}");
    }
    let rows = |system| {
        system_modes_of(&s, system)
            .unwrap()
            .summary
            .iter()
            .map(|r| (r.label, r.field, r.verdict))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rows(System::Power),
        [
            (L::Power, F::Total, false),
            (L::Available, F::Available, false),
            (L::Margin, F::Margin, true)
        ]
    );
    assert_eq!(rows(System::Cdh), [(L::DataRate, F::Total, true)]);
    assert_eq!(rows(System::Thermal), [(L::Heat, F::Total, true)]);
    assert!(rows(System::Aocs).is_empty());
}

/// モードの表の部品ごとの列は、設計のモードのページと電源が電力、ほかの系は状態の名前。対応する系すべてに 1 つずつある。
#[test]
fn mode_levels_cover_the_design_page_and_every_mode_system() {
    use crate::dto::ModeLevels;
    let levels = crate::mode_systems::mode_levels();
    assert_eq!(levels.len(), mode_systems().len() + 1);
    let of = |system| levels.iter().find(|l| l.system == system).unwrap().levels;
    assert_eq!(of(None), ModeLevels::PowerLevels);
    assert_eq!(of(Some(System::Power)), ModeLevels::PowerLevels);
    for system in [System::Aocs, System::Cdh, System::Thermal] {
        assert_eq!(of(Some(system)), ModeLevels::States);
    }
}

/// 読めないレートは、モードが 1 つも無くても不足入力になり、失敗と判定する。読めない値が無ければ、これまでどおり失敗にしない。
/// モードがいくつあっても（日照・蝕の両方を調べても）、同じ不足は 1 件だけ。
#[test]
fn an_unreadable_data_rate_is_reported_once_with_or_without_modes() {
    let mut design = snapshot().design;
    let mut other_mode = design.modes["TEST"].clone();
    other_mode.id = "TEST2".into();
    design.modes.insert(other_mode.id.clone(), other_mode);
    let mut no_modes = design.clone();
    no_modes.modes.clear();
    let clean = system_modes_of(
        &Snapshot::of(no_modes.clone(), Default::default()),
        System::Cdh,
    )
    .unwrap();
    assert!(clean.modes.is_empty() && clean.missing.is_empty() && !fails(&clean));
    for mut design in [design, no_modes] {
        design.parts.get_mut("TEST").unwrap().attr.insert(
            "hk_rate".into(),
            Authored::bare(Value::Scalar(Scalar::new(100.0, "not_a_unit"))),
        );
        let view = system_modes_of(&Snapshot::of(design, Default::default()), System::Cdh).unwrap();
        let paths: Vec<&str> = view.missing.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(paths, ["TEST.hk_rate"]);
        assert!(!view.missing[0].fixes.is_empty());
        assert!(fails(&view));
    }
}

/// 読めない消費電力の部品は、電力と熱の表に値なしで残り、合計は（ほかの部品の値があっても）無し。不足入力に 1 件だけ出て、失敗と判定する。
/// モードの無い設計でも、熱の表は同じ不足を出す。
#[test]
fn an_unreadable_power_keeps_the_part_and_drops_the_total() {
    let mut design = snapshot().design;
    let mut bad = design.parts["TEST"].clone();
    bad.id = "BAD".into();
    bad.attr.insert(
        "power".into(),
        Authored::bare(Value::Scalar(Scalar::new(5.0, "not_a_unit"))),
    );
    design.parts.insert(bad.id.clone(), bad);
    let mode = design.modes.get_mut("TEST").unwrap();
    let state = mode.states["TEST"].clone();
    mode.states.insert("BAD".into(), state);
    for system in [System::Power, System::Thermal] {
        let s = Snapshot::of(design.clone(), Default::default());
        let view = system_modes_of(&s, system).unwrap();
        for values in [&view.modes[0].sunlit, &view.modes[0].eclipse] {
            assert!(values.parts["BAD"].is_none(), "{system:?}");
            assert!(values.parts["TEST"].is_some(), "{system:?}");
            assert!(values.total.is_none() && values.margin.is_none());
            assert_eq!(values.verdict, Some(Verdict::Warning));
        }
        let paths: Vec<&str> = view.missing.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(paths, ["BAD.power"], "{system:?}");
        assert!(!view.missing[0].fixes.is_empty());
        assert!(fails(&view));
    }
    design.modes.clear();
    let view = system_modes_of(&Snapshot::of(design, Default::default()), System::Thermal).unwrap();
    assert!(view.modes.is_empty());
    assert_eq!(view.missing[0].path, "BAD.power");
}

/// 方針のファイルが読めなくても、成熟度を書いた部品が無ければ成長余裕に使わないので、合計と違反は残る。使う部品があれば、不足入力にして合計を消す。
#[test]
fn an_unread_policy_hides_the_totals_only_when_a_part_uses_it() {
    let mut design = snapshot().design;
    set_power_limit(&mut design, 1.0);
    let file = fune_model::path::SettingPath::budget(&["policy"]);
    design
        .load_diagnostics
        .push(fune_model::Diagnostic::error("toml.schema", "unknown field").with_target(file));
    let sunlit = |design: &fune_model::Design| {
        let s = Snapshot::of(design.clone(), Default::default());
        let view = system_modes_of(&s, System::Power).unwrap();
        assert!(fails(&view));
        let missing: Vec<String> = view.missing.iter().map(|m| m.path.clone()).collect();
        (view.modes[0].sunlit.clone(), missing)
    };
    let (values, missing) = sunlit(&design);
    assert!(missing.is_empty(), "{missing:?}");
    assert!(values.total.is_some() && values.margin.is_some());
    assert_eq!(values.verdict, Some(Verdict::Violation));

    // 使わないモードの合計は、成熟度を書いた部品がほかのモードにあっても残る（蝕中だけ使うなら、日照中は残る）
    let mut grown = design.clone();
    let mut other = grown.parts["TEST"].clone();
    other.id = "GROWN".into();
    other.maturity = Some(fune_model::design::Maturity::New);
    grown.parts.insert(other.id.clone(), other);
    // GROWN の日照中と蝕中の状態（`standby` には消費電力が無いので数えず、`off` は 0 W）
    for (id, sunlit, eclipse) in [
        ("BOTH", "on", "on"),
        ("NIGHT", "standby", "on"),
        ("IDLE", "off", "off"),
    ] {
        let mode = serde_json::from_value::<fune_model::design::Mode>(serde_json::json!({
            "id": id, "states": {"TEST": {"state": "on"}, "GROWN": {"state": sunlit}},
            "eclipse": {"GROWN": {"state": eclipse}}
        }))
        .unwrap();
        grown.modes.insert(id.into(), mode);
    }
    let view = system_modes_of(&Snapshot::of(grown, Default::default()), System::Power).unwrap();
    assert_eq!(view.missing[0].path, "budget.policy");
    let has_total = |id: &str| {
        let m = view.modes.iter().find(|m| m.id == id).unwrap();
        [&m.sunlit, &m.eclipse].map(|v| v.total.is_some() && v.available.is_some())
    };
    assert_eq!(has_total("TEST"), [true, true]);
    assert_eq!(has_total("BOTH"), [false, false]);
    assert_eq!(has_total("NIGHT"), [true, false]);
    // 0 W には成長余裕が効かないので、ほかの部品による違反も残る
    assert_eq!(has_total("IDLE"), [true, true]);
    let idle = view.modes.iter().find(|m| m.id == "IDLE").unwrap();
    assert_eq!(idle.sunlit.verdict, Some(Verdict::Violation));

    design.parts.get_mut("TEST").unwrap().maturity =
        Some(fune_model::design::Maturity::OffTheShelf);
    let (values, missing) = sunlit(&design);
    assert_eq!(missing, ["budget.policy"]);
    assert!(values.total.is_none() && values.margin.is_none());
    assert_eq!(values.verdict, Some(Verdict::Warning));
}

/// 読めない発熱の割合の部品は、全部が熱になる扱いにせず値なしにする。
#[test]
fn an_unreadable_heat_fraction_has_no_heat() {
    let mut design = snapshot().design;
    design.parts.get_mut("TEST").unwrap().attr.insert(
        "heat_fraction".into(),
        Authored::bare(Value::Scalar(Scalar::new(0.5, "not_a_unit"))),
    );
    let view = system_modes_of(&Snapshot::of(design, Default::default()), System::Thermal).unwrap();
    assert!(view.modes[0].sunlit.parts["TEST"].is_none());
    assert!(view.modes[0].sunlit.total.is_none());
    assert_eq!(view.missing[0].path, "TEST.heat_fraction");
}

/// 割合が読めない部品は、残った RF 出力（消費電力 10 W を超える 20 W）で発熱を計算して解析の誤りにせず、値なしで残す。
/// 読める部品の値はそのまま出る。
#[test]
fn an_unreadable_heat_fraction_does_not_fall_back_to_the_rf_output() {
    let mut design = snapshot().design;
    let mut bad = design.parts["TEST"].clone();
    bad.id = "BAD".into();
    for (key, value) in [("heat_fraction", 0.5), ("rf_output", 20.0)] {
        bad.attr.insert(
            key.into(),
            Authored::bare(Value::Scalar(Scalar::new(value, "W"))),
        );
    }
    design.parts.insert(bad.id.clone(), bad);
    let mode = design.modes.get_mut("TEST").unwrap();
    let state = mode.states["TEST"].clone();
    mode.states.insert("BAD".into(), state);
    let view = system_modes_of(&Snapshot::of(design, Default::default()), System::Thermal).unwrap();
    let sunlit = &view.modes[0].sunlit;
    assert!(sunlit.parts["BAD"].is_none());
    assert_eq!(sunlit.parts["TEST"].as_ref().unwrap().si, 10.0); // 2 × 10 × 0.5
    assert!(sunlit.total.is_none());
    let paths: Vec<&str> = view.missing.iter().map(|m| m.path.as_str()).collect();
    assert_eq!(paths, ["BAD.heat_fraction"]);
}

/// 一部の状態だけが読めない部品は、読める状態を使うモードでも値なし・合計なし・警告にする（3 つの系で同じ）。
/// 読める状態の値だけで上限を超えていれば、電源の判定は違反のまま。
#[test]
fn a_partly_unreadable_part_has_no_value_in_any_mode() {
    let view = |limit: f64, system: System| {
        let mut design = snapshot().design;
        set_power_limit(&mut design, limit);
        let part = design.parts.get_mut("TEST").unwrap();
        for (key, unit) in [("power", "W"), ("mission_rate", "bit/s")] {
            part.attr.insert(
                key.into(),
                Authored::bare(Value::ByState(
                    [
                        ("on".into(), Authored::bare(Scalar::new(10.0, unit))),
                        ("off".into(), Authored::bare(Scalar::new(0.0, "kg"))),
                    ]
                    .into(),
                )),
            );
        }
        system_modes_of(&Snapshot::of(design, Default::default()), system).unwrap()
    };
    for (system, path) in [
        (System::Power, "TEST.power"),
        (System::Thermal, "TEST.power"),
        (System::Cdh, "TEST.mission_rate"),
    ] {
        let view = view(100.0, system);
        let sunlit = &view.modes[0].sunlit; // 日照中は読める on
        assert!(sunlit.parts["TEST"].is_none(), "{system:?}");
        assert!(sunlit.total.is_none() && sunlit.margin.is_none());
        assert_eq!(sunlit.verdict, Some(Verdict::Warning), "{system:?}");
        assert!(view.missing.iter().any(|m| m.path == path), "{system:?}");
        assert!(fails(&view));
    }
    let over = view(1.0, System::Power);
    assert_eq!(over.modes[0].sunlit.verdict, Some(Verdict::Violation));
    assert!(over.modes[0].sunlit.parts["TEST"].is_none());
}
