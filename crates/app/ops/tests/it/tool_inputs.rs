//! 追加の解析（`tools/<ID>/tool.toml`）の入力のパスが、名前の変更に追随し、使っているものの削除を止めること。
//! fixtures/demo-6u に設定ファイルを足した設計に対して計画を立てる。

use fune_model::check;
use fune_model::design::{RefSite, Referent};
use fune_ops::{Op, OpError, plan};
use fune_store::read::design_of;
use fune_store::{FileSet, Snapshot, apply_changes, load};
use std::path::PathBuf;

const FILE: &str = "tools/drag/tool.toml";
const TOOL: &str = r#"label  = "Drag"
script = "drag.py"

[inputs]
altitude = "conditions.orbit.altitude"
mass     = "CAM.mass"                                 # the camera
position = "conditions.ground.TOKYO_GS.latitude"
loss     = "analysis.comm.link.s_down.pointing_loss"
wire     = "CAM.linear_density"
total    = { analysis = "structure.mass_properties", value = "total_mass" }

[outputs]
force = { dimension = "Force" }
"#;

/// demo-6u に `text` の追加の解析を足したもの。
fn snapshot(text: &str) -> Snapshot {
    let snap =
        load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u")).unwrap();
    let mut files: FileSet = snap.files.clone();
    files.insert(FILE, text);
    Snapshot {
        root: snap.root.clone(),
        design: design_of(&files),
        files,
    }
}

fn after(snap: &Snapshot, op: Op) -> Snapshot {
    let changes = plan(snap, &[op]).unwrap().changes;
    let mut files = snap.files.clone();
    apply_changes(&mut files, &changes);
    Snapshot {
        root: snap.root.clone(),
        design: design_of(&files),
        files,
    }
}

/// 変える名前・Op の作り方・設定ファイルの文字の変わり方。
type Case<'a> = (&'a str, fn(String, String) -> Op, &'a [(&'a str, &'a str)]);

/// 部品・属性・地上局・回線の名前を変えると、入力のパスの同じ区切りだけが変わり、戻すと元のバイト列になる。
#[test]
fn renaming_an_entity_rewrites_the_input_paths() {
    let snap = snapshot(TOOL);
    let errors: Vec<_> = check(&snap.design)
        .into_iter()
        .filter(|d| d.is_error())
        .collect();
    assert_eq!(errors, vec![]);
    let cases: [Case; 4] = [
        (
            "CAM",
            |id, to| Op::RenamePart { id, to },
            &[
                ("\"CAM.mass\"", "\"NEW.mass\""),
                ("\"CAM.linear", "\"NEW.linear"),
            ],
        ),
        (
            "linear_density",
            |id, to| Op::RenameAttribute { id, to },
            &[("CAM.linear_density", "CAM.NEW")],
        ),
        (
            "TOKYO_GS",
            |id, to| Op::RenameGroundStation { id, to },
            &[("ground.TOKYO_GS.", "ground.NEW.")],
        ),
        (
            "s_down",
            |id, to| Op::RenameCommLink { id, to },
            &[("link.s_down.", "link.NEW.")],
        ),
    ];
    for (id, rename, replaced) in cases {
        let new = if id == "linear_density" || id == "s_down" {
            "renamed"
        } else {
            "RENAMED"
        };
        let renamed = after(&snap, rename(id.into(), new.into()));
        let mut want = TOOL.to_owned();
        for (from, to) in replaced {
            want = want.replace(from, &to.replace("NEW", new));
        }
        assert_eq!(renamed.files.get(FILE), Some(want.as_str()), "{id}");
        let back = after(&renamed, rename(new.into(), id.into()));
        assert_eq!(back.files, snap.files, "{id}");
    }
}

/// 入力が名指すものは消せない（部品は参照先が無くなる検査の誤り、属性の定義は使っている解析の名前で断る）。
#[test]
fn an_entity_that_an_input_names_cannot_be_removed() {
    let snap = snapshot(TOOL);
    assert!(
        snap.design
            .references(Referent::Attribute("linear_density"))
            .contains(&RefSite::ToolInput {
                tool: "drag".into(),
                input: "wire".into()
            })
    );
    let ops = [
        Op::RemovePart { id: "CAM".into() },
        Op::RemoveAttribute {
            id: "linear_density".into(),
        },
    ];
    for op in ops {
        let refused = plan(&snap, std::slice::from_ref(&op));
        let text = match refused {
            Err(OpError::Invalid { message }) => message,
            Err(other) => format!("{other:?}"),
            Ok(_) => panic!("{op:?} was accepted"),
        };
        assert!(text.contains("drag"), "{text}");
    }
}
