//! 追加の解析の `[inputs]` に書いた値が、組み込みの解析と同じ条件（ケースの `side`・フェーズの軌道・形態）で集まること。

use fune_model::design::Tool;
use fune_projection::Context;
use fune_projection::tool_inputs::{ToolInputs, ToolValue, tool_inputs};
use serde_json::{Value, json};
use std::path::Path;

fn demo() -> fune_model::Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root).unwrap().design
}

fn tool(inputs: &Value) -> Tool {
    serde_json::from_value(json!({ "id": "t", "inputs": inputs })).unwrap()
}

/// 集めた入力。足りないときは、足りない場所の表示。
fn gather(
    design: &fune_model::Design,
    case: Option<&str>,
    configuration: Option<&str>,
    inputs: &Value,
) -> Result<ToolInputs, Vec<String>> {
    let resolved = fune_model::resolve(design);
    let ctx = Context::new(design, &resolved, case).unwrap();
    tool_inputs(&ctx, &tool(inputs), configuration)
        .map_err(|m| m.into_vec().into_iter().map(|x| x.path).collect())
}

/// 入力 `path` 1 つの値と次元。
fn one(design: &fune_model::Design, case: Option<&str>, path: &str) -> (Value, String) {
    let found = gather(design, case, None, &json!({ "x": path })).unwrap();
    match found.values["x"].clone() {
        ToolValue::Quantity { value, dimension } => (value, dimension),
        other => panic!("{path}: {other:?}"),
    }
}

#[test]
fn values_come_in_si_with_their_quantity() {
    let d = demo();
    let cases = [
        ("conditions.orbit.altitude", json!(550e3), "Length"),
        ("conditions.orbit.eccentricity", json!(0.0), "Dimensionless"),
        ("RW_X.power.on", json!(0.6), "Power"),
        ("CAM.mass", json!(0.92), "Mass"),
        ("budget.mass.system_margin", json!(0.1), "Dimensionless"),
    ];
    for (path, value, dimension) in cases {
        let found = one(&d, None, path);
        assert_eq!(found, (value, dimension.to_owned()), "{path}");
    }
    let (size, dimension) = one(&d, None, "CAM.size");
    assert_eq!(
        (size.as_array().unwrap().len(), dimension.as_str()),
        (3, "Length")
    );
    let (setpoint, _) = one(&d, None, "HTR_BAT.setpoint");
    assert!(setpoint["min"].as_f64() < setpoint["max"].as_f64());

    let plain = json!({ "count": "CAM.count", "source": "conditions.orbit.propagator" });
    let found = gather(&d, None, None, &plain).unwrap().values;
    assert_eq!(found["count"], ToolValue::Plain(json!(1)));
    assert_eq!(found["source"], ToolValue::Plain(json!("j2")));
}

/// ケースの `side` と、ケースのフェーズの軌道は、組み込みの解析と同じように効く。
#[test]
fn the_case_selects_the_side_and_the_orbit() {
    let mut d = demo();
    assert_eq!(one(&d, Some("eclipse_worst"), "RW_X.power.on").0, 0.75);
    assert_eq!(one(&d, Some("cold_safe"), "RW_X.power.on").0, 0.5);
    let altitude = "conditions.orbit.altitude";
    assert_eq!(one(&d, Some("cold_safe"), altitude).0, 550e3);
    d.cases.get_mut("cold_safe").unwrap().phase = Some("DISPOSAL".into());
    assert_eq!(one(&d, Some("cold_safe"), altitude).0, 250e3);
    // フェーズの軌道は丸ごと置き換わるので、書かれていないキーは足りない（設計の軌道の値で補わない）
    let ltdn = json!({ "x": "conditions.orbit.ltdn" });
    assert!(gather(&d, None, None, &ltdn).is_ok());
    let missing = gather(&d, Some("cold_safe"), None, &ltdn).unwrap_err();
    assert_eq!(missing, ["phases.DISPOSAL.orbit.ltdn"]);
}

/// 計算した値は `structure.mass_properties` の結果と同じで、形態にも従う。質量の無い部品を知らせる。
#[test]
fn computed_values_are_those_of_the_mass_properties() {
    let mut d = demo();
    let names = [
        "total_mass",
        "center_of_mass",
        "inertia",
        "principal_moments",
    ];
    let inputs: Value = names
        .iter()
        .map(|n| {
            (
                (*n).to_owned(),
                json!({ "analysis": "structure.mass_properties", "value": n }),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    let of = |found: &ToolInputs, name: &str| match &found.values[name] {
        ToolValue::Quantity { value, .. } => value.clone(),
        other => panic!("{other:?}"),
    };
    let mut seen = Vec::new();
    for configuration in [None, Some("STOWED")] {
        let found = gather(&d, None, configuration, &inputs).unwrap();
        let resolved = fune_model::resolve(&d);
        let ctx = Context::new(&d, &resolved, None).unwrap();
        let id = "structure.mass_properties";
        let (input, _) = fune_projection::project_json_with_configuration(id, &ctx, configuration);
        let output = sat_analysis::catalog::run_json(id, input.unwrap()).unwrap();
        for name in names {
            let expected = &output["summary"][name];
            // 出力のベクトルは { x, y, z }、テンソルは { m }
            let expected = match (expected.get("x"), expected.get("m")) {
                (Some(x), _) => json!([x, expected["y"], expected["z"]]),
                (_, Some(rows)) => rows.clone(),
                _ => expected.clone(),
            };
            assert_eq!(of(&found, name), expected, "{name} {configuration:?}");
        }
        assert_eq!(
            found.configuration.as_ref().map(|c| c.0.as_str()),
            configuration
        );
        assert!(found.uncounted.is_empty());
        seen.push(of(&found, "inertia"));
    }
    assert_ne!(seen[0], seen[1]);

    d.parts
        .insert("NOTE".into(), fune_model::design::Part::new("NOTE"));
    let found = gather(&d, None, None, &inputs).unwrap();
    assert_eq!(found.uncounted, ["NOTE"]);
    // 質量特性を使わない解析には関係が無い
    let mass = gather(&d, None, None, &json!({ "x": "CAM.mass" })).unwrap();
    assert!(mass.uncounted.is_empty());
}

/// 足りないものは 1 度にすべて名指しする。
#[test]
fn everything_missing_is_named_at_once() {
    let inputs =
        json!({ "a": "conditions.orbit.raan", "b": "CAM.temp_max.none", "c": "GONE.mass" });
    let mut missing = gather(&demo(), None, None, &inputs).unwrap_err();
    missing.sort();
    assert_eq!(missing.len(), 3, "{missing:?}");
    assert!(missing.contains(&"conditions.orbit.raan".to_owned()));
    assert!(missing.contains(&"GONE.mass".to_owned()));
}
