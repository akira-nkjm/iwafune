//! ベクトルとノズルの値の検査: 有限でない数。
use fune_model::builtin;
use fune_model::check::check_value_against;
use fune_model::value::{Value, ValueType, Vector3, value_from_text};

fn codes(attr: &str, v: &Value) -> Vec<&'static str> {
    check_value_against(&builtin::attributes()[attr], v, &[])
        .into_iter()
        .map(|f| f.1)
        .collect()
}

#[test]
fn components_that_are_not_finite_are_errors() {
    for bad in [f64::NAN, f64::INFINITY] {
        let v = Value::Vec3(Vector3::unitless(bad, 0.0, 1.0));
        assert_eq!(codes("boresight", &v), ["vector.not_finite"]);
    }
    let mut apex = Vector3::unitless(0.0, f64::NAN, 0.0);
    apex.unit = Some("mm".into());
    assert_eq!(
        codes("cone_apex", &Value::Vec3(apex)),
        ["vector.not_finite"]
    );

    let def = &builtin::attributes()["nozzles"];
    assert_eq!(def.value_type, ValueType::Nozzles);
    let text = "a: exhaust 0 0 -1, position 0 0 5 mm";
    let Value::Nozzles(good) = value_from_text(text, def.value_type).unwrap() else {
        panic!("nozzles")
    };
    assert!(codes("nozzles", &Value::Nozzles(good.clone())).is_empty());
    let mut bad = good.clone();
    bad.get_mut("a").unwrap().exhaust.x = f64::NAN;
    assert_eq!(codes("nozzles", &Value::Nozzles(bad)), ["unit.parse"]);
    let mut bad = good;
    bad.get_mut("a").unwrap().position.as_mut().unwrap().y = f64::INFINITY;
    assert_eq!(codes("nozzles", &Value::Nozzles(bad)), ["unit.parse"]);
}
