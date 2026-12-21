//! スラスタの `tank` の読み取りは、推進系の入力が採用する部品（役割 `propulsion_thruster`・`thruster` と、マヌーバが指す部品）と同じ集合を対象にする。
//! 役割が違う部品をマヌーバが指していても、その `tank` がタンクでなければ不足入力になる。

use fune_model::Design;
use fune_model::value::{Authored, Value};
use fune_projection::{Context, ProjectionError, project_json};
use std::path::Path;

fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

fn missing_paths(d: &Design) -> Vec<String> {
    let resolved = fune_model::resolve(d);
    let ctx = Context::new(d, &resolved, Some("hot_imaging")).unwrap();
    match project_json("propulsion.maneuvers", &ctx) {
        Ok(_) => Vec::new(),
        Err(ProjectionError::Missing(m)) => m.into_vec().into_iter().map(|x| x.path).collect(),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn a_thruster_of_another_role_that_a_maneuver_names_has_its_tank_read() {
    let mut d = demo();
    assert_eq!(missing_paths(&d), Vec::<String>::new());
    let ept = d.parts.get_mut("EPT").unwrap();
    // 役割が推進系のスラスタでも RCS でもない部品（マヌーバが指しているので、推進系の入力は採用する）
    ept.kind = Some("component".into());
    ept.attr.insert(
        fune_model::Id::new("tank"),
        Authored::bare(Value::Text("OBC".into())),
    );
    let missing = missing_paths(&d);
    assert!(missing.iter().any(|p| p == "EPT.tank"), "{missing:?}");
}
