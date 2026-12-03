//! 機体座標の位置・姿勢（`PartRow.body`）と取付の根。
use fune_service::{Workspace, query};
use std::path::Path;

fn demo() -> Workspace {
    Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
        .expect("demo")
}

/// 機体座標の位置・姿勢は、取付のある部品と取付の根（`BUS_FRAME`。姿勢を書かなければ原点・恒等）に付き、未配置の部品には付かない。
#[test]
fn body_pose_covers_mounted_parts_and_the_mount_root() {
    let ws = demo();
    let design = query::design_view(&ws).unwrap();
    let part = |id: &str| design.parts.iter().find(|p| p.id == id).unwrap();
    let root = part("BUS_FRAME");
    assert!(root.mount.is_none());
    let body = root.body.as_ref().expect("root body pose");
    assert!(body.root);
    assert_eq!(body.position, [0.0, 0.0, 0.0]);
    assert_eq!(body.orientation, [1.0, 0.0, 0.0, 0.0]);
    let panel = part("PANEL_PX").body.as_ref().expect("mounted body pose");
    assert!(!panel.root);
    assert!((panel.position[0] - 0.05).abs() < 1e-12);
    for p in design
        .parts
        .iter()
        .filter(|p| p.mount.is_none() && p.id != "BUS_FRAME")
    {
        assert!(p.body.is_none(), "{} is not placed", p.id);
    }
    // 根も機体座標で動かせる: 書く姿勢は取付先を持たない `Place`（位置はそのまま根の `[pose]`）
    let op = fune_service::edit::place_body_op(
        &ws,
        "BUS_FRAME",
        &fune_model::value::Vector3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
            unit: Some("mm".into()),
            frame: None,
        },
        None,
        None,
    )
    .unwrap();
    let fune_ops::Op::Place {
        on,
        point,
        position,
        ..
    } = op
    else {
        panic!("{op:?}")
    };
    assert_eq!((on, point), (None, None));
    assert_eq!(
        position.map(|p| (p.x, p.unit)),
        Some((1.0, Some("mm".into())))
    );
}

/// 取付の付け替えと一緒に機体座標で置く: 付け替えた取付で読み直した相対位置になり、取付点だけ渡す・無い取付先・
/// 無い形態との組み合わせは断る。
#[test]
fn body_placement_with_a_new_mount() {
    let ws = demo();
    let mm = |x: f64, y: f64, z: f64| fune_model::value::Vector3 {
        x,
        y,
        z,
        unit: Some("mm".into()),
        frame: None,
    };
    let op = fune_service::edit::place_body_mounted_op(
        &ws,
        "RW_X",
        Some(("PANEL_MZ", None)),
        &mm(10.0, 20.0, 30.0),
        None,
        None,
    )
    .unwrap();
    let fune_ops::Op::Place {
        on,
        point,
        position,
        ..
    } = op
    else {
        panic!("{op:?}")
    };
    assert_eq!((on.as_deref(), point), (Some("PANEL_MZ"), None));
    // 位置の値（取付先の機体座標を引いた相対位置）は CLI のパリティテストで 2 段の結果と比べる
    assert!(position.is_some());
    let at = |mount: Option<(&str, Option<&str>)>, cfg: Option<&str>| {
        fune_service::edit::place_body_mounted_op(&ws, "RW_X", mount, &mm(0.0, 0.0, 0.0), None, cfg)
    };
    assert!(at(Some(("", Some("RW_SLOT_X"))), None).is_err());
    assert!(at(Some(("NOPE", None)), None).is_err());
    assert!(at(Some(("PANEL_MZ", None)), Some("NOPE")).is_err());
}
