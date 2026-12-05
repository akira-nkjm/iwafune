//! 部品ファイルの `[joint]` の書き込み: `[pose]` の次、`[mount_points.*]` の前の正規の位置に入り、
//! 新しく作ったファイルと同じ形で、`fune fmt` を通っても変わらず、外すと元のバイトに戻る。

use fune_model::design::{Joint, JointLaw, Mount, Part, Pose};
use fune_model::value::{Quantity, RangeValue, Vector3};
use fune_store::FileSet;
use fune_store::format::format_text;
use fune_store::write::Edits;
use fune_store::write::part::{new_part_text, set_joint};

const FILE: &str = "parts/SAP.toml";

fn part() -> Part {
    let mut p = Part::new("SAP");
    p.kind = Some("structure".into());
    p.mount = Some(Mount {
        load: None,
        on: "BUS".into(),
        point: Some("HINGE".into()),
    });
    p.pose = Some(Pose {
        position: Some(Vector3 {
            unit: Some("mm".into()),
            ..Vector3::unitless(0.0, 111.5, 0.0)
        }),
        orientation: None,
    });
    p.mount_points.insert(
        "CELL_AREA".into(),
        Pose {
            position: Some(Vector3 {
                unit: Some("mm".into()),
                ..Vector3::unitless(2.0, 113.0, 0.0)
            }),
            orientation: None,
        },
    );
    p
}

fn tracking() -> Joint {
    Joint {
        track: Some(Vector3::unitless(1.0, 0.0, 0.0)),
        range: Some(RangeValue {
            min: -180.0,
            max: 180.0,
            unit: "deg".into(),
        }),
        ..Joint::new(Vector3::unitless(0.0, 1.0, 0.0), JointLaw::SunTracking)
    }
}

/// 既にあるファイルに関節を書いた本文。
fn written(existing: &str, joint: Option<&Joint>) -> String {
    let mut set = FileSet::new();
    set.insert(FILE, existing);
    let mut edits = Edits::new(&set);
    set_joint(&mut edits, FILE, joint).unwrap();
    edits.files().get(FILE).unwrap().to_string()
}

#[test]
fn a_joint_lands_after_the_pose_like_in_a_fresh_file() {
    let plain = new_part_text(&part());
    assert!(!plain.contains("[joint]"));
    let mut with = part();
    with.joint = Some(tracking());
    let fresh = new_part_text(&with);
    let edited = written(&plain, with.joint.as_ref());
    assert_eq!(edited, fresh);
    let at = |s: &str| edited.find(s).unwrap();
    assert!(at("[pose]") < at("[joint]") && at("[joint]") < at("[mount_points."));
    assert!(edited.contains(
        "[joint]\naxis  = { x = 0.0, y = 1.0, z = 0.0 }\nlaw   = \"sun_tracking\"\ntrack = { x = 1.0, y = 0.0, z = 0.0 }\nrange = { min = -180.0, max = 180.0, unit = \"deg\" }\n"
    ));
    // `fune fmt` は変えない
    assert_eq!(format_text(FILE, &edited).unwrap(), edited);
    // 外すと元のバイトに戻る
    assert_eq!(written(&edited, None), plain);
}

#[test]
fn changing_the_law_keeps_the_canonical_key_order() {
    let mut p = part();
    p.joint = Some(tracking());
    let tracked = new_part_text(&p);
    let fixed = Joint {
        angle: Some(Quantity::new(30.0, "deg")),
        ..Joint::new(Vector3::unitless(0.0, 0.0, 1.0), JointLaw::Fixed)
    };
    p.joint = Some(fixed.clone());
    let fresh = new_part_text(&p);
    // `track` と `range` が消え、`angle` が入る。編集の結果は新しく作ったファイルと同じ
    assert_eq!(written(&tracked, Some(&fixed)), fresh);
    assert!(fresh.contains("angle = { value = 30.0, unit = \"deg\" }"));
    assert!(!fresh.contains("track") && !fresh.contains("range"));
    assert_eq!(format_text(FILE, &fresh).unwrap(), fresh);
}
