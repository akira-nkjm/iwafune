//! 状態別の値の 1 セルを書くときに、書いていない状態の値と出典が残ること（fixtures/demo-6u に対して計画を立てる）。

use fune_model::value::{Provenance, Scalar, Value};
use fune_model::{Id, resolve};
use fune_ops::{Op, plan};
use fune_store::{Snapshot, apply_changes, load, read::design_of};
use std::path::PathBuf;

fn snapshot() -> Snapshot {
    load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u")).unwrap()
}

fn applied(snap: &Snapshot, ops: &[Op]) -> Snapshot {
    let p = plan(snap, ops).unwrap();
    let mut files = snap.files.clone();
    apply_changes(&mut files, &p.changes);
    Snapshot {
        root: snap.root.clone(),
        design: design_of(&files),
        files,
    }
}

fn scalar(v: f64) -> Value {
    Value::Scalar(Scalar::new(v, "W"))
}

fn set_power(part: &str, state: Option<&str>, v: f64, from: Option<Provenance>) -> Op {
    Op::SetValue {
        part: part.into(),
        attr: "power".into(),
        state: state.map(Into::into),
        value: scalar(v),
        from,
    }
}

/// カタログの値が「どの状態でも同じ」とき、部品の 1 状態のセルだけを書いても、ほかの状態はカタログの値のまま読める。
#[test]
fn writing_one_state_keeps_the_catalog_constant_for_other_states() {
    let snap = applied(
        &snapshot(),
        &[Op::SetCatalogValue {
            item: "local/rw_10mNms".into(),
            attr: "power".into(),
            state: None,
            value: scalar(1.0),
            from: None,
        }],
    );
    let snap = applied(&snap, &[set_power("RW_Y", Some("on"), 2.0, None)]);
    let resolved = resolve(&snap.design);
    let part = &resolved.parts["RW_Y"];
    assert_eq!(part.at_state("power", "on").unwrap().value, 2.0);
    for state in ["off", "idle", "peak"] {
        assert_eq!(part.at_state("power", state).unwrap().value, 1.0, "{state}");
    }
}

/// 出典付きの定数を状態別へ広げても、書き換えていない状態の出典は残る。
#[test]
fn expanding_a_constant_keeps_the_source_of_the_other_states() {
    let from = Provenance {
        source: Some("ds_vendor".into()),
        ..Default::default()
    };
    let snap = applied(
        &snapshot(),
        &[set_power("RW_X", None, 1.0, Some(from.clone()))],
    );
    let snap = applied(&snap, &[set_power("RW_X", Some("on"), 2.0, None)]);
    let cells = match &snap.design.parts["RW_X"].attr[&Id::new("power")].value {
        Value::ByState(cells) => cells.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(cells["off"].from, Some(from));
    assert_eq!(cells["on"].from, None);
}
