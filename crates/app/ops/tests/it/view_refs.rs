//! 図の配置（`view/<図>.toml`）の参照: 部品・ネットを消すとノードと線が刈り込まれ、名前を変えると
//! ノードのキーと線のキー（`ネット:始点>終点`）がすべて書き換わる。取り消すと配置のファイルは元のバイト列に戻る。
//! fixtures/demo-6u の写しに対して適用する（デモには図の配置が無いので、テストが作る）。

use fune_model::design::{ViewEdge, ViewNode};
use fune_ops::{ApplyOptions, Op, ViewNodePos, apply, plan, undo};
use fune_store::read::scan;
use fune_store::{FileSet, load};
use std::path::{Path, PathBuf};

const VIEW: &str = "view/electrical.toml";

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn files(root: &Path) -> FileSet {
    scan(root).unwrap()
}

fn node(id: &str, x: i32) -> ViewNodePos {
    ViewNodePos {
        id: id.into(),
        x,
        y: 20,
        w: None,
        h: None,
    }
}

fn edge(y: i32) -> ViewEdge {
    ViewEdge {
        points: vec![[0, y], [80, y], [80, 200]],
        source_side: None,
        target_side: None,
        source_offset: Some(12),
        target_offset: None,
    }
}

fn edge_op(key: &str, y: i32) -> Op {
    Op::SetViewEdge {
        view: "electrical".into(),
        key: key.into(),
        edge: edge(y),
    }
}

/// 図の配置のある、デモの写し。部品 XTRA・ネット LVDS_STX・P5V・P12V のノードと線を持つ。
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    copy_dir(&demo, dir.path());
    let ops = [
        Op::CreatePart {
            id: "XTRA".into(),
            group: Some("aocs".into()),
            group_under: vec![],
            catalog: None,
            kind: Some("reaction_wheel".into()),
            count: None,
            label: None,
            mode_state: None,
        },
        Op::SetViewLayout {
            view: "electrical".into(),
            nodes: vec![
                node("CAM", 10),
                node("LVDS_STX", 30),
                node("P5V", 50),
                node("PCDU", 70),
                node("XTRA", 90),
            ],
            remove: vec![],
        },
        edge_op("P5V:PCDU.OUT2>CAM.PWR", 10),
        edge_op("P5V:PCDU.OUT2>XTRA.PWR", 20),
        edge_op("LVDS_STX:OBC.LVDS1>STX.DATA", 30),
        edge_op("LVDS_STX+SPW_PL:OBC.LVDS1>CAM.SPW", 40),
        edge_op("P12V+P5V:(P5V)>CAM.PWR", 50),
    ];
    apply(dir.path(), &ops, &ApplyOptions::default()).unwrap();
    dir
}

fn view_text(root: &Path) -> String {
    files(root).get(VIEW).unwrap().to_owned()
}

fn edge_keys(root: &Path) -> Vec<String> {
    load(root).unwrap().design.views["electrical"]
        .edge
        .keys()
        .cloned()
        .collect()
}

fn node_keys(root: &Path) -> Vec<String> {
    load(root).unwrap().design.views["electrical"]
        .nodes
        .keys()
        .cloned()
        .collect()
}

fn view_diagnostics(root: &Path) -> Vec<String> {
    let snap = load(root).unwrap();
    fune_model::check(&snap.design)
        .iter()
        .filter(|d| d.code.starts_with("view."))
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect()
}

#[test]
fn removing_a_part_prunes_its_node_and_lines() {
    let dir = project();
    let root = dir.path();
    assert!(view_diagnostics(root).is_empty());
    let before = files(root);
    let op = Op::RemovePart { id: "XTRA".into() };
    // プレビューに刈り込むキーが出る（見た目だけなので拒まない）
    let p = plan(&load(root).unwrap(), std::slice::from_ref(&op)).unwrap();
    assert_eq!(p.removed.len(), 1, "{:?}", p.removed);
    assert_eq!(p.removed[0].path, VIEW);
    assert_eq!(
        p.removed[0].keys,
        ["nodes.XTRA", "edge.P5V:PCDU.OUT2>XTRA.PWR"]
    );
    apply(root, &[op], &ApplyOptions::default()).unwrap();
    assert_eq!(
        node_keys(root),
        ["CAM", "LVDS_STX", "P5V", "PCDU"],
        "{}",
        view_text(root)
    );
    assert!(!edge_keys(root).iter().any(|k| k.contains("XTRA")));
    assert_eq!(edge_keys(root).len(), 4);
    assert!(view_diagnostics(root).is_empty());
    // 取り消すと配置のファイルは元のバイト列に戻る
    undo(root).unwrap();
    assert_eq!(files(root), before);
}

#[test]
fn removing_a_net_prunes_its_node_and_every_line_through_it() {
    let dir = project();
    let root = dir.path();
    let before = files(root);
    let op = Op::RemoveNet {
        id: "LVDS_STX".into(),
    };
    let p = plan(&load(root).unwrap(), std::slice::from_ref(&op)).unwrap();
    assert_eq!(
        p.removed[0].keys,
        [
            "nodes.LVDS_STX",
            "edge.LVDS_STX+SPW_PL:OBC.LVDS1>CAM.SPW",
            "edge.LVDS_STX:OBC.LVDS1>STX.DATA"
        ]
    );
    apply(root, &[op], &ApplyOptions::default()).unwrap();
    assert_eq!(node_keys(root), ["CAM", "P5V", "PCDU", "XTRA"]);
    assert_eq!(
        edge_keys(root),
        [
            "P12V+P5V:(P5V)>CAM.PWR",
            "P5V:PCDU.OUT2>CAM.PWR",
            "P5V:PCDU.OUT2>XTRA.PWR"
        ]
    );
    assert!(view_diagnostics(root).is_empty());
    undo(root).unwrap();
    assert_eq!(files(root), before);
}

#[test]
fn renaming_a_part_rewrites_the_node_and_the_ends_of_every_line() {
    let dir = project();
    let root = dir.path();
    let before = files(root);
    let old = load(root).unwrap().design.views["electrical"].clone();
    apply(
        root,
        &[Op::RenamePart {
            id: "PCDU".into(),
            to: "MAIN_PCDU".into(),
        }],
        &ApplyOptions::default(),
    )
    .unwrap();
    let new = load(root).unwrap().design.views["electrical"].clone();
    assert!(new.nodes.contains_key("MAIN_PCDU") && !new.nodes.contains_key("PCDU"));
    assert_eq!(new.nodes["MAIN_PCDU"], old.nodes["PCDU"]);
    // 線の値（経路）は変わらず、キーだけが変わる
    assert_eq!(
        new.edge["P5V:MAIN_PCDU.OUT2>CAM.PWR"],
        old.edge["P5V:PCDU.OUT2>CAM.PWR"]
    );
    assert_eq!(
        new.edge["P5V:MAIN_PCDU.OUT2>XTRA.PWR"],
        old.edge["P5V:PCDU.OUT2>XTRA.PWR"]
    );
    assert!(
        !edge_keys(root)
            .iter()
            .any(|k| k.contains("PCDU.") && !k.contains("MAIN_PCDU."))
    );
    // 部品を指さない線のキーは、そのまま
    assert!(new.edge.contains_key("LVDS_STX:OBC.LVDS1>STX.DATA"));
    assert!(view_diagnostics(root).is_empty());
    undo(root).unwrap();
    assert_eq!(files(root), before);
}

#[test]
fn renaming_a_net_rewrites_the_node_and_the_lines_and_keeps_the_nets_sorted() {
    let dir = project();
    let root = dir.path();
    let before = files(root);
    apply(
        root,
        &[Op::RenameNet {
            id: "P5V".into(),
            to: "Z5V".into(),
        }],
        &ApplyOptions::default(),
    )
    .unwrap();
    assert_eq!(node_keys(root), ["CAM", "LVDS_STX", "PCDU", "XTRA", "Z5V"]);
    // まとめた線のネットは ID 順（`P12V+Z5V`）、分岐点の端 `(P5V)` も替わる
    assert_eq!(
        edge_keys(root),
        [
            "LVDS_STX+SPW_PL:OBC.LVDS1>CAM.SPW",
            "LVDS_STX:OBC.LVDS1>STX.DATA",
            "P12V+Z5V:(Z5V)>CAM.PWR",
            "Z5V:PCDU.OUT2>CAM.PWR",
            "Z5V:PCDU.OUT2>XTRA.PWR"
        ]
    );
    assert!(view_diagnostics(root).is_empty());
    undo(root).unwrap();
    assert_eq!(files(root), before);
}

/// 図の配置を持たない設計は、部品・ネットの削除と名前の変更で `view/` に何も足さず、何も載せない。
#[test]
fn a_design_without_views_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    copy_dir(&demo, dir.path());
    let snap = load(dir.path()).unwrap();
    assert!(snap.design.views.is_empty());
    for op in [
        Op::RemoveNet {
            id: "LVDS_STX".into(),
        },
        Op::RenameNet {
            id: "P5V".into(),
            to: "Z5V".into(),
        },
        Op::RenamePart {
            id: "PCDU".into(),
            to: "MAIN_PCDU".into(),
        },
    ] {
        let p = plan(&snap, &[op]).unwrap();
        assert!(p.removed.is_empty());
        assert!(p.changes.iter().all(|c| !c.path.starts_with("view/")));
    }
}

/// 図の配置が、消す部品・ネットに触れていなければ、そのファイルは変わらない。
#[test]
fn a_view_that_does_not_mention_the_target_is_not_rewritten() {
    let dir = project();
    let snap = load(dir.path()).unwrap();
    let node: ViewNode = snap.design.views["electrical"].nodes["CAM"];
    assert_eq!(node.x, 10);
    let p = plan(
        &snap,
        &[Op::RemoveNet {
            id: "CAN_BUS".into(),
        }],
    )
    .unwrap();
    assert!(p.removed.is_empty());
    assert!(p.changes.iter().all(|c| c.path != VIEW));
}

/// 索引: 部品は自分のノードと、端に持つ線を、ネットは自分のノードと、通す線・分岐点の端を返す。
/// グループは線のキーに現れないので、ノードだけ。
#[test]
fn the_index_lists_view_nodes_and_lines() {
    use fune_model::design::{RefSite, Referent};
    let dir = project();
    // グループのノードも置く（置かないと、グループの索引が空でも下の比べ方が通ってしまう）
    apply(
        dir.path(),
        &[Op::SetViewLayout {
            view: "electrical".into(),
            nodes: vec![node("aocs", 110)],
            remove: vec![],
        }],
        &ApplyOptions::default(),
    )
    .unwrap();
    let d = load(dir.path()).unwrap().design;
    let view = |s: &RefSite| match s {
        RefSite::ViewNode { .. } => Some("node".to_owned()),
        RefSite::ViewEdge { key, .. } => Some(key.clone()),
        _ => None,
    };
    let of = |r: Referent| -> Vec<String> { d.references(r).iter().filter_map(view).collect() };
    assert_eq!(
        of(Referent::Part("XTRA")),
        ["node", "P5V:PCDU.OUT2>XTRA.PWR"]
    );
    assert_eq!(
        of(Referent::Net("P5V")),
        [
            "node",
            "P12V+P5V:(P5V)>CAM.PWR",
            "P5V:PCDU.OUT2>CAM.PWR",
            "P5V:PCDU.OUT2>XTRA.PWR"
        ]
    );
    // グループのノードを置いてあるので、索引はそのノードだけを返す
    assert_eq!(of(Referent::Group("aocs")), ["node"]);
}
