//! 属性の値の形の往復と、出典の付いた値の 1 行 1 要素の形（§10.2 の 3）。

use super::*;

fn roundtrip(src: &str, hint: Option<ValueType>) -> Authored<Value> {
    let doc: toml::Table = toml::from_str(&format!("v = {src}")).unwrap();
    let value = decode_value(&doc["v"], hint).unwrap();
    let encoded = encode_value(&value);
    let mut out = toml_edit::DocumentMut::new();
    out.insert("v", encoded);
    let again: toml::Table = toml::from_str(&out.to_string()).unwrap();
    assert_eq!(decode_value(&again["v"], hint).unwrap(), value, "{out}");
    value
}

#[test]
fn values_round_trip() {
    let s = roundtrip(
        r#"{ value = 0.62, unit = "kg", from = { source = "x", note = "n" } }"#,
        None,
    );
    assert!(matches!(s.value, Value::Scalar(Scalar { value, .. }) if value == 0.62));
    assert!(matches!(roundtrip("0.6", None).value, Value::Scalar(_)));
    assert!(matches!(
        roundtrip(r#"{ value = 1.0, min = 0.8, max = 1.3, unit = "W" }"#, None).value,
        Value::Scalar(Scalar { min: Some(_), .. })
    ));
    assert!(matches!(
        roundtrip(
            r#"{ on = { value = 1.0, unit = "W" }, off = { value = 0.0, unit = "W" } }"#,
            None
        )
        .value,
        Value::ByState(_)
    ));
    assert!(matches!(
        roundtrip("{ x = 0.0, y = 0.0, z = 1.0 }", None).value,
        Value::Vec3(_)
    ));
    assert!(matches!(
        roundtrip("{ w = 1.0, x = 0.0, y = 0.0, z = 0.0 }", None).value,
        Value::Quat(_)
    ));
    assert!(matches!(
        roundtrip(r#"{ min = -20.0, max = 60.0, unit = "degC" }"#, None).value,
        Value::Range(_)
    ));
    assert!(matches!(
        roundtrip(r#""al6061""#, Some(ValueType::Enum)).value,
        Value::Enum(_)
    ));
    assert!(matches!(roundtrip("true", None).value, Value::Bool(true)));
    // 曲線（1 変数の関数）。引数・値の配列と単位が往復する
    let curve = roundtrip(
        r#"{ at = [0.0, 10.0], at_unit = "km^2/s^2", values = [480.0, 360.5], unit = "kg" }"#,
        None,
    );
    assert!(matches!(
        &curve.value,
        Value::Curve(c) if c.at == [0.0, 10.0] && c.values == [480.0, 360.5] && c.unit == "kg"
    ));
    assert!(
        encoded_text(&curve).contains(r#"at = [0.0, 10.0]"#),
        "{}",
        encoded_text(&curve)
    );
}

#[test]
fn rejects_unknown_keys() {
    let doc: toml::Table = toml::from_str(r#"v = { value = 1.0, unti = "kg" }"#).unwrap();
    assert!(decode_value(&doc["v"], None).is_err());
}

fn encoded_text(value: &Authored<Value>) -> String {
    let mut doc = toml_edit::DocumentMut::new();
    let mut attr = Table::new();
    attr.insert("v", encode_value(value));
    doc.insert("attr", Item::Table(attr));
    crate::profile::finish(doc)
}

#[test]
fn sourced_values_are_written_one_element_per_line() {
    let s = roundtrip(
        r#"{ value = 115.0, unit = "g", from = { source = "ds_example", note = "Mass [g]: 115." } }"#,
        None,
    );
    assert_eq!(
        encoded_text(&s),
        "[attr.v]\nvalue       = 115.0\nunit        = \"g\"\nfrom.source = \"ds_example\"\nfrom.note   = \"Mass [g]: 115.\"\n"
    );
    let range = roundtrip(
        r#"{ min = -20.0, max = 60.0, unit = "degC", from = { source = "x" } }"#,
        None,
    );
    assert_eq!(
        encoded_text(&range),
        "[attr.v]\nmin         = -20.0\nmax         = 60.0\nunit        = \"degC\"\nfrom.source = \"x\"\n"
    );
    let cells = roundtrip(
        r#"{ off = { value = 0.0, unit = "W" }, on = { value = 1.0, unit = "W", from = { source = "x" } } }"#,
        None,
    );
    assert_eq!(
        encoded_text(&cells),
        "[attr.v]\noff            = { value = 0.0, unit = \"W\" }\non.value       = 1.0\non.unit        = \"W\"\non.from.source = \"x\"\n"
    );
    // 出典の無い値は 1 行のまま
    let bare = roundtrip(r#"{ value = 1.0, unit = "kg" }"#, None);
    assert_eq!(
        encoded_text(&bare),
        "[attr]\nv = { value = 1.0, unit = \"kg\" }\n"
    );
}

#[test]
fn both_forms_read_to_the_same_value() {
    let old: toml::Table = toml::from_str(
        "[attr]\nmass = { value = 1.0, unit = \"kg\", from = { source = \"x\", note = \"n\" } }\n[attr.power]\non = { value = 2.0, unit = \"W\", from = { source = \"y\" } }\n",
    )
    .unwrap();
    let new: toml::Table = toml::from_str(
        "[attr.mass]\nvalue = 1.0\nunit = \"kg\"\nfrom.source = \"x\"\nfrom.note = \"n\"\n\n[attr.power]\non.value = 2.0\non.unit = \"W\"\non.from.source = \"y\"\n",
    )
    .unwrap();
    for key in ["mass", "power"] {
        let a = decode_value(&old["attr"][key], None).unwrap();
        let b = decode_value(&new["attr"][key], None).unwrap();
        assert_eq!(a, b, "{key}");
    }
}

/// 状態の名前が値の形のキー（`x`・`w`・`m`・`at`・`table`・`min`+`max`・`value`・`from`）と同じでも、
/// スカラー型の属性では状態ごとの値として読め、書いたとおりに往復する（#696）。
#[test]
fn state_names_that_look_like_value_keys_round_trip() {
    let hint = Some(ValueType::Scalar);
    for names in [
        vec!["x"],
        vec!["on", "x"],
        vec!["w"],
        vec!["m"],
        vec!["at"],
        vec!["table"],
        vec!["min", "max"],
        vec!["value"],
        vec!["value", "off"],
        vec!["from"],
        vec!["x", "y", "z"],
    ] {
        let cells: BTreeMap<String, Authored<Scalar>> = names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                (
                    (*n).to_string(),
                    Authored::bare(Scalar::new(1.0 + i as f64, "W")),
                )
            })
            .collect();
        let value = Authored::bare(Value::ByState(cells));
        let text = encoded_text(&value);
        let doc: toml::Table = toml::from_str(&text).unwrap();
        let back = decode_value(&doc["attr"]["v"], hint)
            .unwrap_or_else(|e| panic!("{names:?}: {e}\n{text}"));
        assert_eq!(back, value, "{names:?}\n{text}");
    }
    // 単位の無い状態 `value` も、スカラーと取り違えずに往復する
    let cells = BTreeMap::from([("value".to_string(), Authored::bare(Scalar::new(2.0, "")))]);
    let value = Authored::bare(Value::ByState(cells));
    let text = encoded_text(&value);
    let doc: toml::Table = toml::from_str(&text).unwrap();
    assert_eq!(
        decode_value(&doc["attr"]["v"], hint).unwrap(),
        value,
        "{text}"
    );
}

/// 通常のスカラーは、型の手掛かりがあっても今までどおり読める。
#[test]
fn scalar_hint_keeps_plain_scalars() {
    let hint = Some(ValueType::Scalar);
    for src in [
        r#"{ value = 1.0, unit = "W" }"#,
        r#"{ value = 1.0, min = 0.5, max = 2.0, unit = "W" }"#,
    ] {
        let doc: toml::Table = toml::from_str(&format!("v = {src}")).unwrap();
        let v = decode_value(&doc["v"], hint).unwrap();
        assert!(matches!(v.value, Value::Scalar(_)), "{src}");
    }
}

/// クォータニオンの出典（`from`）が書き出しで落ちない（#696）。
#[test]
fn quaternion_keeps_its_source() {
    let v = roundtrip(
        r#"{ w = 1.0, x = 0.0, y = 0.0, z = 0.0, from = { source = "ds" } }"#,
        None,
    );
    assert!(v.from.is_some());
    assert!(
        encoded_text(&v).contains("from.source"),
        "{}",
        encoded_text(&v)
    );
}

/// 3×3 テンソルの座標系（`frame`）が書き出しで落ちない（#696）。
#[test]
fn tensor_keeps_its_frame() {
    let v = roundtrip(
        r#"{ m = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], unit = "kg*m^2", frame = "body" }"#,
        None,
    );
    assert!(matches!(&v.value, Value::Tensor3(t) if t.frame.as_deref() == Some("body")));
}

/// ノズル: 出典が無ければ 1 行 1 本、あれば 1 行 1 要素。どちらも読み直すと同じ値になる。名前は値の形のキーと同じ綴り（`x`・`at`）でもよい。
#[test]
fn nozzles_round_trip_with_and_without_a_source() {
    let hint = Some(ValueType::Nozzles);
    let bare = roundtrip(
        r#"{ x = { exhaust = { x = 0, y = 0.0, z = -1.0 }, position = { x = 20.0, y = 0.0, z = -50.0, unit = "mm" }, half_angle = { value = 20.0, unit = "deg" } }, at = { exhaust = { x = 0.0, y = 0.6, z = -0.8 } } }"#,
        hint,
    );
    assert!(matches!(&bare.value, Value::Nozzles(n) if n.len() == 2 && n["at"].position.is_none()));
    let text = encoded_text(&bare);
    assert!(
        text.contains("at = { exhaust = { x = 0.0, y = 0.6, z = -0.8 } }"),
        "{text}"
    );
    let sourced = roundtrip(
        r#"{ a = { exhaust = { x = 0.0, y = 0.0, z = -1.0 } }, from = { source = "ds" } }"#,
        hint,
    );
    assert_eq!(sourced.from.unwrap().source.as_deref(), Some("ds"));
    for bad in [
        r#"{ a = { position = { x = 0.0, y = 0.0, z = 0.0, unit = "mm" } } }"#,
        r#"{ a = { exhaust = { x = 0.0, y = 0.0, z = 1.0 }, angle = 3.0 } }"#,
        r#"{ a = 1.0 }"#,
    ] {
        let doc: toml::Table = toml::from_str(&format!("v = {bad}")).unwrap();
        assert!(decode_value(&doc["v"], hint).is_err(), "{bad}");
    }
}
