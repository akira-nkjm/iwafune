//! 関節 `[joint]` の Op（`SetJoint`。fixtures/demo-6u に対して計画だけを立てる）: 正規の位置に 1 つの表が入り、
//! `to_cli` は読み直せる形、検査の誤りになる関節と無い部品は拒み、外す Op は関節の無い部品では何も変えない。

use fune_model::design::{Joint, JointLaw};
use fune_model::value::{Quantity, RangeValue, Vector3};
use fune_ops::{ApplyOptions, Op, OpError, apply, plan, to_cli};
use fune_store::{Snapshot, load};
use std::path::{Path, PathBuf};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// 関節の無いデモ（デモは `SAP_PY` に太陽追尾の関節を持つので、一時コピーから Op で外して読み直す）。
/// 一時ディレクトリは読み終えてから消す。
fn snapshot() -> Snapshot {
    let dir = tempfile::tempdir().unwrap();
    let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    copy_dir(&demo, dir.path());
    apply(dir.path(), &[set("SAP_PY", None)], &ApplyOptions::default()).unwrap();
    load(dir.path()).unwrap()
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

fn set(part: &str, joint: Option<Joint>) -> Op {
    Op::SetJoint {
        part: part.into(),
        joint,
    }
}

#[test]
fn a_joint_is_written_in_one_table_and_removed_again() {
    let snap = snapshot();
    let op = set("SAP_PY", Some(tracking()));
    let p = plan(&snap, std::slice::from_ref(&op)).unwrap();
    assert_eq!(p.changes.len(), 1);
    let after = p.changes[0].after.as_deref().unwrap();
    assert!(after.contains(
        "[joint]\naxis  = { x = 0.0, y = 1.0, z = 0.0 }\nlaw   = \"sun_tracking\"\ntrack = { x = 1.0, y = 0.0, z = 0.0 }\nrange = { min = -180.0, max = 180.0, unit = \"deg\" }\n"
    ));
    assert_eq!(p.design.parts["SAP_PY"].joint, Some(tracking()));
    assert_eq!(
        to_cli(&op),
        vec![
            "fune part joint SAP_PY --axis \"0 1 0\" --law sun_tracking --track \"1 0 0\" \"--range=-180 .. 180 deg\""
        ]
    );
    assert_eq!(
        to_cli(&set("SAP_PY", None)),
        vec!["fune part joint SAP_PY --rm"]
    );
    // 付けてから外すと、元の部品ファイルのまま
    let removed = plan(&snap, &[op, set("SAP_PY", None)]).unwrap();
    assert!(removed.changes.is_empty(), "{:?}", removed.changes);
}

#[test]
fn a_joint_that_fails_the_check_or_names_no_part_is_refused() {
    let snap = snapshot();
    let mut zero = tracking();
    zero.axis = Vector3::unitless(0.0, 0.0, 0.0);
    assert!(matches!(
        plan(&snap, &[set("SAP_PY", Some(zero))]),
        Err(OpError::Rejected { .. })
    ));
    let mut lonely = tracking();
    lonely.track = None;
    assert!(matches!(
        plan(&snap, &[set("SAP_PY", Some(lonely))]),
        Err(OpError::Rejected { .. })
    ));
    let bad_unit = Joint {
        angle: Some(Quantity::new(1.0, "kg")),
        ..Joint::new(Vector3::unitless(0.0, 0.0, 1.0), JointLaw::Fixed)
    };
    assert!(matches!(
        plan(&snap, &[set("SAP_PY", Some(bad_unit))]),
        Err(OpError::Rejected { .. })
    ));
    assert!(matches!(
        plan(&snap, &[set("NO_SUCH", Some(tracking()))]),
        Err(OpError::NotFound { .. })
    ));
    // 関節の無い部品から外しても何も変わらない
    let nothing = plan(&snap, &[set("SAP_PY", None)]).unwrap();
    assert!(nothing.changes.is_empty());
}
