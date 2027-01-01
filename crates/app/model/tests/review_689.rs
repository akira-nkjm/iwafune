//! 設計モデルの診断と設定の回帰試験。

use fune_model::design::*;
use fune_model::path::SettingPath;
use fune_model::value::*;
use fune_model::{Design, check};

fn load<T: serde::de::DeserializeOwned>(body: &str) -> T {
    toml::from_str(body).unwrap()
}

#[test]
fn old_phase_orbit_settings_point_to_the_phase() {
    let mut d = Design::default();
    d.phases.insert("OPS".into(), load(
        "id = 'OPS'\n[orbit]\nduration = {value = 1, unit = 'yr'}\n[orbit.decay]\nmax_lifetime = {value = 25, unit = 'yr'}",
    ));
    let hits: Vec<_> = check(&d)
        .into_iter()
        .filter(|x| x.code == "setting.moved_to_requirement")
        .collect();
    for field in ["orbit.duration", "orbit.decay.max_lifetime"] {
        assert!(
            hits.iter()
                .any(|x| x.target == Some(fune_model::target::Target::phase("OPS", Some(field)))),
            "{hits:?}"
        );
    }
}

fn requirement(id: &str, quantity: &str, kind: &str, value: &str, verify: &str) -> Requirement {
    load(&format!(
        "id = '{id}'\nstatement = 's'\nquantity = '{quantity}'\n[constraint]\nkind = '{kind}'\nvalue = {value}\n[verify]\n{verify}"
    ))
}

#[test]
fn frequency_criteria_are_siblings_across_analyses() {
    let mut d = Design::default();
    let modal = requirement(
        "MODAL",
        "Frequency",
        "at_least",
        "{value = 100, unit = 'Hz'}",
        "analysis = 'structure.modal_estimate'\ncheck = 'lateral'",
    );
    let launch = requirement(
        "FIT",
        "Frequency",
        "at_least",
        "{value = 50, unit = 'Hz'}",
        "analysis = 'structure.launch_fit'\ncheck = 'frequency:lateral'",
    );
    d.requirements.insert(modal.id.clone(), modal.clone());
    d.requirements.insert(launch.id.clone(), launch.clone());
    assert_eq!(d.criterion_siblings(&modal), ["FIT"]);
    assert_eq!(d.criterion_siblings(&launch), ["MODAL"]);
}

#[test]
fn wrong_declared_dimension_excludes_a_criterion() {
    let mut d = Design::default();
    let r = requirement(
        "DOD",
        "Mass",
        "at_most",
        "{value = 0.2}",
        "analysis = 'power.energy_balance'\ncheck = 'dod'",
    );
    d.requirements.insert(r.id.clone(), r);
    assert!(d.criterion("power.energy_balance", "dod").is_none());
}

#[test]
fn negative_and_nonfinite_allocations_are_reported() {
    for value in ["-1", "nan", "inf"] {
        let mut d = Design::default();
        d.budget.allocation = load(&format!(
            "[mass.alloc]\npower = {{value = {value}, unit = 'kg'}}"
        ));
        assert!(
            check(&d)
                .iter()
                .any(|x| x.code == "budget.allocation_value"),
            "{value}"
        );
    }
}

#[test]
fn fixed_angle_defaults_and_endpoints_use_the_analysis_range() {
    for (angle, min) in [
        ("", 0.1),
        ("angle = {value = 0.0000000001, unit = 'rad'}", 0.000000001),
    ] {
        let mut d = Design::default();
        let mut part = Part::new("P");
        part.joint = Some(load(&format!(
            "law = 'fixed'\naxis = {{x = 0, y = 1, z = 0}}\nrange = {{min = {min:.12}, max = 1, unit = 'rad'}}\n{angle}"
        )));
        d.parts.insert("P".into(), part);
        assert!(
            check(&d).iter().any(|x| x.code == "joint.angle_range"),
            "{angle}"
        );
    }
}

#[test]
fn attitude_laws_report_unused_axes_and_orientation() {
    for (kind, field, value) in [
        ("sun_pointing", "along_track", "{x = 1, y = 0, z = 0}"),
        ("nadir_pointing", "secondary", "{x = 1, y = 0, z = 0}"),
        ("inertial", "axis", "{x = 1, y = 0, z = 0}"),
        (
            "body_pointing",
            "orientation",
            "{w = 1, x = 0, y = 0, z = 0}",
        ),
    ] {
        let law: AttitudeLawSetting = load(&format!("law = '{kind}'\n{field} = {value}"));
        assert!(
            law.problems().iter().any(|p| p.key == field),
            "{kind}.{field}"
        );
    }
}

#[test]
fn built_in_descriptions_are_english() {
    for (id, def) in fune_model::builtin::attributes() {
        if let Some(description) = &def.description {
            assert!(
                !description
                    .chars()
                    .any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}')),
                "{id}"
            );
        }
    }
}

#[test]
fn direction_descriptions_match_the_attribute() {
    for (id, description) in [
        ("spin_axis", "rotation"),
        ("axis", "dipole"),
        ("boresight", "line of sight"),
    ] {
        assert!(
            fune_model::builtin::attributes()[id]
                .description
                .as_deref()
                .unwrap()
                .contains(description),
            "{id}"
        );
    }
}

#[test]
fn nan_orientation_is_invalid() {
    let mut d = Design::default();
    let mut part = Part::new("P");
    part.pose = Some(load("[orientation]\nw = nan\nx = 0\ny = 0\nz = 0"));
    d.parts.insert("P".into(), part);
    assert!(
        check(&d)
            .iter()
            .any(|x| x.message.to_lowercase().contains("quaternion"))
    );
}

#[test]
fn nonscalar_attribute_cannot_have_a_numeric_default() {
    let d: AttributeDef = load("id = 'peer'\nlabel = 'x'\ntype = 'text'\ndefault = 1");
    assert!(
        fune_model::check::attribute_def_problems(&d)
            .iter()
            .any(|(code, _)| *code == "def.default")
    );
}

#[test]
fn custom_definition_ids_are_case_insensitively_unique() {
    let mut d = Design::default();
    for id in ["gain", "GAIN"] {
        d.attributes.insert(
            id.into(),
            load(&format!("id = '{id}'\nlabel = 'x'\ntype = 'text'")),
        );
        d.kinds
            .insert(id.into(), load(&format!("id = '{id}'\nlabel = 'x'")));
    }
    assert_eq!(
        check(&d)
            .iter()
            .filter(|x| x.code == "id.duplicate")
            .count(),
        2
    );
}

#[test]
fn invalid_kind_ids_are_reported() {
    let mut d = Design::default();
    for id in ["2k", "a.b", "con"] {
        d.kinds
            .insert(id.into(), load(&format!("id = '{id}'\nlabel = 'x'")));
    }
    assert_eq!(
        check(&d).iter().filter(|x| x.code == "id.invalid").count(),
        3
    );
}

#[test]
fn nonfinite_constraint_is_reported_and_excluded_from_criteria() {
    let mut d = Design::default();
    let r = requirement(
        "R",
        "Mass",
        "at_most",
        "{value = nan, unit = 'kg'}",
        "budget = 'mass'",
    );
    d.requirements.insert(r.id.clone(), r);
    assert!(
        check(&d)
            .iter()
            .any(|x| x.code == "requirement.constraint_value")
    );
    assert!(d.budget_limit(BudgetKind::Mass).is_none());
}

#[test]
fn negative_temperature_tolerance_remains_negative() {
    let mut d = Design::default();
    d.requirements.insert("R".into(), load("id = 'R'\nstatement = 's'\nquantity = 'Temperature'\n[constraint]\nkind = 'equal'\nvalue = {value = 20, unit = 'degC'}\ntolerance = {value = -1, unit = 'degC'}"));
    assert!(check(&d).iter().any(|x| x.code == "requirement.tolerance"));
}

#[test]
fn invalid_budget_dimension_is_reported_once() {
    let mut d = Design::default();
    d.requirements.insert(
        "R".into(),
        requirement(
            "R",
            "Length",
            "at_most",
            "{value = 1, unit = 'm'}",
            "budget = 'mass'",
        ),
    );
    let hits: Vec<_> = check(&d)
        .into_iter()
        .filter(|x| x.code.ends_with("_dimension"))
        .collect();
    assert_eq!(hits.len(), 1, "{hits:?}");
}

#[test]
fn thermal_surface_named_value_is_a_number_leaf() {
    let mut d = Design::default();
    d.analysis.thermal = Some(load("[surface.PANEL]\nvalue = 1.0"));
    let path = SettingPath::analysis(&["thermal", "surface", "PANEL", "value"]);
    assert!(
        d.setting_entries()
            .iter()
            .any(|e| e.path == path && e.value == Some(SettingValue::Number(1.0)))
    );
}

#[test]
fn unset_thermal_case_label_is_text() {
    let keys = ["case".into(), "hot".into(), "label".into()];
    assert_eq!(
        setting_from_text("123", ThermalSettings::field_shape(&keys).as_ref()).unwrap(),
        SettingValue::Text("123".into())
    );
}

#[test]
fn local_name_error_does_not_allow_hyphens() {
    let message = fune_model::id::validate_local_name("bad-name")
        .unwrap_err()
        .to_string();
    assert!(!message.contains("`-`"), "{message}");
}

#[test]
fn vector_with_spaced_unit_round_trips() {
    let value = SettingValue::Vector(Vector3 {
        unit: Some("m / s".into()),
        ..Vector3::unitless(0.0, 1.0, 0.0)
    });
    assert_eq!(
        setting_from_text(&setting_to_text(&value), Some(&value)).unwrap(),
        value
    );
}

#[test]
fn explicitly_typed_text_preserves_padding() {
    let value = SettingValue::Text("  note  ".into());
    assert_eq!(
        value_from_text("  note  ", ValueType::Text).unwrap(),
        Value::Text("  note  ".into())
    );
    assert_eq!(
        setting_from_text(&setting_to_text(&value), Some(&value)).unwrap(),
        value
    );
}

#[test]
fn settings_list_round_trip_preserves_commas_inside_elements() {
    let value = SettingValue::List(vec!["A,B".into(), " C ".into(), "".into()]);
    assert_eq!(
        setting_from_text(&setting_to_text(&value), Some(&value)).unwrap(),
        value
    );
}

#[test]
fn invalid_nested_unset_does_not_drop_scalar() {
    use fune_model::design::record_field::patched;
    let p: Phase = load("label = 'Ops'");
    assert_eq!(patched(&p, "label.extra", None).unwrap(), p);
}

#[test]
fn rewriting_a_maneuver_keeps_provenance_of_unchanged_quantities() {
    use fune_model::design::provenance::keep_provenance;
    let old: Maneuver = load(
        "category = 'insertion'\nmethod = 'low_thrust'\n[target]\naltitude = {value = 600, unit = 'km', from = {note = 'ref'}}",
    );
    let same: Maneuver = load(
        "category = 'insertion'\nmethod = 'low_thrust'\n[target]\naltitude = {value = 600, unit = 'km'}",
    );
    let changed: Maneuver = load(
        "category = 'insertion'\nmethod = 'low_thrust'\n[target]\naltitude = {value = 700, unit = 'km'}",
    );
    assert_eq!(keep_provenance(&old, &same), old);
    assert_eq!(keep_provenance(&old, &changed), changed);
}

#[test]
fn local_catalog_path_outside_the_project_is_an_error() {
    for path in ["../outside", "/abs", "a/../../b", "C:/x"] {
        let mut d = Design::default();
        d.project.catalogs.push(CatalogSource {
            name: "local".into(),
            path: Some(path.into()),
            git: None,
            rev: None,
        });
        assert!(
            check(&d).iter().any(|x| x.code == "catalog.path_outside"),
            "{path}"
        );
    }
    let mut d = Design::default();
    d.project.catalogs.push(CatalogSource {
        name: "local".into(),
        path: Some("catalog".into()),
        git: None,
        rev: None,
    });
    assert!(!check(&d).iter().any(|x| x.code == "catalog.path_outside"));
}

#[test]
fn custom_part_reference_attribute_is_indexed_and_checked() {
    use fune_model::design::{RefSite, Referent};
    let mut d = Design::default();
    d.attributes.insert(
        "peer".into(),
        load("id = 'peer'\nlabel = 'x'\ntype = 'text'\nreferences = 'part'"),
    );
    let mut a = Part::new("A");
    a.attr.insert(
        "peer".into(),
        Authored {
            value: Value::Text("B".into()),
            from: None,
        },
    );
    d.parts.insert("A".into(), a);
    // B が無いうちは参照先なし
    assert!(check(&d).iter().any(|x| x.code == "ref.part"));
    d.parts.insert("B".into(), Part::new("B"));
    assert!(!check(&d).iter().any(|x| x.code == "ref.part"));
    assert_eq!(
        d.references(Referent::Part("B")),
        vec![RefSite::PartAttr {
            part: "A".into(),
            attr: "peer".into()
        }]
    );
}

#[test]
fn nonfinite_initial_backlog_is_a_range_error() {
    for value in ["nan", "inf", "-1"] {
        let mut d = Design::default();
        d.analysis.comm = Some(load(&format!(
            "[initial_backlog]\nvalue = {value}\nunit = 'bit'"
        )));
        assert!(
            check(&d).iter().any(|x| x.code == "setting.range"),
            "{value}"
        );
    }
}

#[test]
fn per_part_thermal_node_keys_are_references_without_thermal_settings() {
    use fune_model::design::{RefSite, Referent};
    let mut d = Design::default();
    d.parts.insert("BAT".into(), Part::new("BAT"));
    d.requirements.insert(
        "R".into(),
        requirement(
            "R",
            "Temperature",
            "at_least",
            "{value = 0, unit = 'degC'}",
            "analysis = 'thermal.steady'\ncheck = 'range_low:BAT:operating'",
        ),
    );
    assert!(d.analysis.thermal.is_none());
    assert!(
        d.references(Referent::Part("BAT"))
            .iter()
            .any(|s| matches!(s, RefSite::RequirementCheck { .. }))
    );
}

#[test]
fn fov_axis_is_a_reference_to_the_direction_attribute() {
    use fune_model::design::{RefSite, Referent};
    let mut d = Design::default();
    d.attributes.insert("look".into(), load("id = 'look'\nlabel = 'x'\ntype = 'vec3'\ndimension = 'Dimensionless'\nunit_vector = true"));
    d.attributes.insert(
        "cone".into(),
        load("id = 'cone'\nlabel = 'x'\ntype = 'scalar'\ndimension = 'Angle'\nfov_axis = 'look'"),
    );
    assert_eq!(
        d.references(Referent::Attribute("look")),
        vec![RefSite::AttributeFovAxis {
            attribute: "cone".into()
        }]
    );
}

fn power_by_state(cells: &[(&str, f64)]) -> Authored<Value> {
    let by_state = cells
        .iter()
        .map(|(state, w)| {
            (
                (*state).to_owned(),
                Authored {
                    value: Scalar::new(*w, "W"),
                    from: None,
                },
            )
        })
        .collect();
    Authored {
        value: Value::ByState(by_state),
        from: None,
    }
}

fn design_with_catalog_power(unit_attr: &str) -> Design {
    let mut d = Design::default();
    d.sources
        .insert("DS".into(), load("id = 'DS'\nkind = 'datasheet'"));
    d.attributes.insert(
        "draw".into(),
        load(&format!(
            "id = 'draw'\nlabel = 'x'\ntype = 'scalar'\nby_state = true\n{unit_attr}"
        )),
    );
    let item = CatalogItem {
        id: "local/c".into(),
        kind: "k".into(),
        label: None,
        label_en: None,
        manufacturer: None,
        part_number: None,
        maturity: None,
        tags: vec![],
        datasheet: None,
        source: Some("DS".into()),
        attr: [("draw".into(), power_by_state(&[("on", 2.0), ("off", 1.0)]))].into(),
        ports: Default::default(),
    };
    d.catalog.insert(item.id.clone(), item);
    let mut p = Part::new("P");
    p.catalog = Some("local/c".into());
    p.attr.insert("draw".into(), power_by_state(&[("on", 3.0)]));
    d.parts.insert("P".into(), p);
    d
}

#[test]
fn inherited_state_cells_keep_the_catalog_item_source() {
    use fune_model::resolve::{Evidence, resolve};
    let d = design_with_catalog_power("dimension = 'Power'");
    // 上書きしていない `off` のセルは、品の出典（データシート）の根拠になる。上書きした `on` は出典が無いので根拠が無い
    assert_eq!(
        resolve(&d).parts["P"].attr["draw"].evidence,
        Evidence::Unsourced
    );
    let mut d = d;
    d.parts
        .get_mut("P")
        .unwrap()
        .attr
        .insert("draw".into(), power_by_state(&[("on", 3.0)]));
    if let Some(a) = d.parts.get_mut("P").unwrap().attr.get_mut("draw")
        && let Value::ByState(m) = &mut a.value
    {
        m.get_mut("on").unwrap().from = Some(Provenance {
            source: Some("DS".into()),
            at: None,
            note: None,
        });
    }
    assert_eq!(
        resolve(&d).parts["P"].attr["draw"].evidence,
        Evidence::Datasheet
    );
}

#[test]
fn omitted_dimension_comes_from_the_first_unit() {
    use fune_model::resolve::resolve;
    let d = design_with_catalog_power("units = ['W', 'mW']");
    assert_eq!(
        resolve(&d).parts["P"].attr["draw"].dimension.as_deref(),
        Some("Power")
    );
}

#[test]
fn maneuver_after_cycles_are_reported_for_the_members_only() {
    let mut d = Design::default();
    for (id, after) in [("A", "B"), ("B", "A"), ("C", "A"), ("S", "S")] {
        let m: Maneuver = load(&format!(
            "category = 'insertion'\nmethod = 'impulsive'\nafter = '{after}'"
        ));
        d.maneuvers
            .insert(id.into(), Maneuver { id: id.into(), ..m });
    }
    let cyclic: Vec<_> = check(&d)
        .into_iter()
        .filter(|x| x.code == "maneuver.cycle")
        .collect();
    assert_eq!(cyclic.len(), 3, "{cyclic:?}"); // A・B・S。A に続くだけの C は輪の外
}

#[test]
fn quantity_provenance_on_nets_must_name_a_source() {
    let mut d = Design::default();
    let net: Net = load(
        "id = 'CAN'\nkind = 'data'\n[bitrate]\nvalue = 1\nunit = 'Mbit/s'\nfrom = {source = 'nosuch'}",
    );
    d.nets.insert("CAN".into(), net);
    let hits: Vec<_> = check(&d)
        .into_iter()
        .filter(|x| x.code == "ref.source")
        .collect();
    assert_eq!(hits.len(), 1, "{hits:?}");
    d.sources
        .insert("nosuch".into(), load("id = 'nosuch'\nkind = 'datasheet'"));
    assert!(!check(&d).iter().any(|x| x.code == "ref.source"));
}

/// 品の定数に位置だけを書いて出典を省いたとき、状態ごとの上書きで補う未編集のセルも、品の出典（`source`）を根拠にする。
/// カタログ単体の解決（位置だけの出典でも品の出典に落ちる）と部品の解決を一致させる（#731）。
#[test]
fn a_catalog_constant_with_only_a_position_falls_back_to_the_item_source_in_a_part() {
    use fune_model::resolve::{Evidence, resolve, resolve_catalog_item};
    let mut d = design_with_catalog_power("dimension = 'Power'");
    let mut kind: KindDef = load("id = 'k'\nlabel = 'k'\nstates = ['on', 'off']");
    kind.id = "k".into();
    d.kinds.insert("k".into(), kind);
    let item = d.catalog.get_mut("local/c").unwrap();
    item.attr.insert(
        "draw".into(),
        Authored {
            value: Value::Scalar(Scalar::new(2.0, "W")),
            from: Some(Provenance {
                source: None,
                at: Some("p.1".into()),
                note: None,
            }),
        },
    );
    let item = d.catalog["local/c"].clone();
    assert_eq!(
        resolve_catalog_item(&d, &item)["draw"].evidence,
        Evidence::Datasheet
    );
    // 部品は `on` だけを、品と同じ出典で上書きする。`off` は品の定数から補われ、品の出典の根拠になる
    let p = d.parts.get_mut("P").unwrap();
    if let Some(a) = p.attr.get_mut("draw")
        && let Value::ByState(m) = &mut a.value
    {
        m.get_mut("on").unwrap().from = Some(Provenance {
            source: Some("DS".into()),
            at: None,
            note: None,
        });
    }
    assert_eq!(
        resolve(&d).parts["P"].attr["draw"].evidence,
        Evidence::Datasheet
    );
}
