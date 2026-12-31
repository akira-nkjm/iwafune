use super::*;

fn outputs() -> BTreeMap<String, ToolOutput> {
    [("torque", "Torque"), ("ratio", "Dimensionless")]
        .into_iter()
        .map(|(name, dimension)| {
            let declared = ToolOutput {
                dimension: dimension.into(),
                label: None,
            };
            (name.to_owned(), declared)
        })
        .collect()
}

/// `torque` と `checks` の中身だけを差し替えた結果を読む。
fn read_with(torque: &str, checks: &str) -> Result<ToolResult, String> {
    let text = format!(
        r#"{{"protocol":"fune-tool/1","status":"ok","new_field":1,"checks":{checks},
            "output":{{"torque":{torque},"ratio":{{"value":10,"unit":"dB"}},"note":{{"value":"free"}}}}}}"#
    );
    read(&text, &outputs())
}

/// 宣言した値は SI になり、宣言していない値は返されたまま残る。
#[test]
fn declared_values_become_si_and_the_rest_is_kept() {
    let result = read_with(
        r#"{"value":[2,-4],"unit":"mN*m"}"#,
        r#"[{"key":"t","verdict":"warning","margin":0.1}]"#,
    )
    .unwrap();
    assert_eq!(
        Value::Object(result.output),
        json!({
            "torque": { "value": [0.002, -0.004], "unit": "N*m", "dimension": "Torque" },
            "ratio": { "value": 10.0, "unit": "", "dimension": "Dimensionless" },
            "note": { "value": "free" }
        })
    );
    let check = &result.checks[0];
    assert_eq!((check.label.as_str(), check.margin), ("t", Some(0.1)));
    assert_eq!(check.verdict, Verdict::Warning);

    let range = read_with(r#"{"value":{"min":1,"max":2},"unit":"N*m"}"#, "[]").unwrap();
    assert_eq!(
        range.output["torque"]["value"],
        json!({ "min": 1.0, "max": 2.0 })
    );
}

#[test]
fn a_result_that_cannot_be_used_says_why() {
    for (torque, reason) in [
        ("0.002", "needs a value and a unit"),
        (r#"{"value":1}"#, "needs a value and a unit"),
        (r#"{"value":1,"unit":"kg"}"#, "`kg` is not a unit of Torque"),
        (r#"{"value":1,"unit":"mJ"}"#, "belong to another quantity"),
        (r#"{"value":1,"unit":"Nm"}"#, "cannot read the unit `Nm`"),
        (r#"{"value":"1","unit":"N*m"}"#, "must be a number"),
        (r#"{"value":1e300,"unit":"TN*Tm"}"#, "not a finite number"),
    ] {
        let error = read_with(torque, "[]").unwrap_err();
        assert!(error.starts_with("Output `torque`: "), "{error}");
        assert!(error.contains(reason), "{error}");
    }
    let good = r#"{"value":1,"unit":"N*m"}"#;
    for (checks, reason) in [
        (r#"[{"key":" ","verdict":"ok"}]"#, "empty `key`"),
        (
            r#"[{"key":"a","verdict":"ok"},{"key":"a","verdict":"ok"}]"#,
            "Two checks",
        ),
        (r#"[{"key":"a","verdict":"good"}]"#, "good"),
    ] {
        let error = read_with(good, checks).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn a_failure_a_missing_output_and_another_version_are_told_apart() {
    let error = |text: &str| read(text, &outputs()).unwrap_err();
    assert_eq!(
        error(r#"{"protocol":"fune-tool/1","status":"failed","error":"no solution"}"#),
        "no solution"
    );
    assert!(
        error(r#"{"protocol":"fune-tool/1","status":"failed"}"#)
            .contains("without giving a reason")
    );
    assert!(
        error(r#"{"protocol":"fune-tool/1","status":"ok","output":{}}"#).contains("has no `ratio`")
    );
    assert!(error(r#"{"protocol":"fune-tool/2","status":"ok"}"#).contains("fune-tool/2"));
    assert!(error("Traceback").contains("does not have the form"));
}
