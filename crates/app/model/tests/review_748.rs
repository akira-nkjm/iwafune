//! レビュー指摘（#727, PR #748）の回帰試験。

use fune_model::design::*;
use fune_model::value::{Scalar, Value};

fn def(body: &str) -> AttributeDef {
    toml::from_str(body).unwrap()
}

fn codes(def: &AttributeDef, unit: &str) -> Vec<&'static str> {
    let value = Value::Scalar(Scalar::new(1.0, unit));
    fune_model::check::check_value_against(def, &value, &[])
        .into_iter()
        .map(|f| f.1)
        .collect()
}

/// 名前の無い次元（`g/m`）の単位だけを持つ属性でも、異次元の単位は `unit.dimension` で拒否する。
#[test]
fn an_unnamed_dimension_from_unit_expressions_is_still_checked() {
    let d = def("id = 'lin'\nlabel = 'x'\ntype = 'scalar'\nunits = ['g/m']");
    assert!(!codes(&d, "g/m").contains(&"unit.dimension"));
    assert!(!codes(&d, "kg/m").contains(&"unit.dimension"));
    assert!(codes(&d, "s").contains(&"unit.dimension"));
}
