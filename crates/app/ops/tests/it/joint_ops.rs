//! 関節 `[joint]` の Op（`SetJoint`。fixtures/demo-6u に対して計画だけを立てる）: 正規の位置に 1 つの表が入り、
//! `to_cli` は読み直せる形、検査の誤りになる関節と無い部品は拒み、外す Op は関節の無い部品では何も変えない。

use fune_model::design::{Joint, JointLaw, JointOverride, JointOverrideSite};
use fune_model::value::{Provenance, Quantity, RangeValue, Vector3};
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

/// `fune part joint` と GUI は関節を文字列から作り直すので、値と単位を変えていない量の出典は残り、変えた量の出典は消える。
#[test]
fn rewriting_a_joint_keeps_the_source_of_an_unchanged_quantity() {
    let snap = snapshot();
    let limited = |rate: f64, from: Option<Provenance>| Joint {
        max_rate: Some(Quantity {
            from,
            ..Quantity::new(rate, "deg/s")
        }),
        ..tracking()
    };
    let source = Provenance {
        note: Some("drive datasheet".into()),
        ..Provenance::default()
    };
    let sourced = set("SAP_PY", Some(limited(0.5, Some(source.clone()))));
    let after = |next: Joint| {
        let p = plan(&snap, &[sourced.clone(), set("SAP_PY", Some(next))]).unwrap();
        let joint = p.design.parts["SAP_PY"].joint.clone().unwrap();
        joint.max_rate.unwrap().from
    };
    let mut other_axis = limited(0.5, None);
    other_axis.axis = Vector3::unitless(0.0, 0.0, 1.0);
    assert_eq!(after(other_axis), Some(source));
    assert_eq!(after(limited(0.6, None)), None);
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

fn demo() -> Snapshot {
    load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u")).unwrap()
}

fn fixed(deg: f64) -> JointOverride {
    JointOverride {
        law: JointLaw::Fixed,
        track: None,
        angle: Some(Quantity::new(deg, "deg")),
    }
}

fn mode(id: &str) -> JointOverrideSite {
    JointOverrideSite::Mode(id.into())
}

fn stowed() -> JointOverrideSite {
    JointOverrideSite::Configuration("STOWED".into())
}

fn over(site: JointOverrideSite, joint: Option<JointOverride>) -> Op {
    Op::SetJointOverride {
        part: "SAP_PY".into(),
        site,
        joint,
    }
}

/// 上書きはそのモードか形態のファイルだけを変え、外すと元に戻る。
#[test]
fn an_override_changes_one_file_and_is_removed_again() {
    let snap = demo();
    for (site, file, flag) in [
        (mode("SAFE"), "modes/SAFE.toml", "--mode SAFE"),
        (
            stowed(),
            "configurations/STOWED.toml",
            "--configuration STOWED",
        ),
    ] {
        let op = over(site.clone(), Some(fixed(30.0)));
        let p = plan(&snap, std::slice::from_ref(&op)).unwrap();
        let files: Vec<_> = p.changes.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(files, [file]);
        assert_eq!(
            to_cli(&op),
            [format!(
                "fune part joint SAP_PY {flag} --law fixed --angle \"30 deg\""
            )]
        );
        let back = plan(&snap, &[op, over(site, None)]).unwrap();
        assert!(back.changes.is_empty(), "{:?}", back.changes);
    }
}

#[test]
fn a_wrong_override_is_refused() {
    let snap = demo();
    // 範囲（±90°）の外、関節の無い部品、無いモード、書かれていない上書きの削除
    assert!(matches!(
        plan(&snap, &[over(mode("SAFE"), Some(fixed(120.0)))]),
        Err(OpError::Rejected { .. })
    ));
    let no_joint = Op::SetJointOverride {
        part: "OBC".into(),
        site: stowed(),
        joint: Some(fixed(0.0)),
    };
    assert!(matches!(
        plan(&snap, &[no_joint]),
        Err(OpError::Rejected { .. })
    ));
    for op in [
        over(mode("NO_SUCH"), Some(fixed(0.0))),
        over(mode("SAFE"), None),
        over(stowed(), None),
    ] {
        assert!(matches!(plan(&snap, &[op]), Err(OpError::NotFound { .. })));
    }
}

/// 部品の名前の変更は上書きのキーに届き、関節か部品を消すと上書きも消える。モードの写しは上書きも写す。
#[test]
fn overrides_follow_the_part_and_the_copy_of_a_mode() {
    let snap = demo();
    let written = [
        over(mode("SAFE"), Some(fixed(30.0))),
        over(stowed(), Some(fixed(0.0))),
    ];
    let with = |more: Op| {
        let ops = [written.as_slice(), &[more]].concat();
        plan(&snap, &ops).unwrap().design
    };
    let renamed = with(Op::RenamePart {
        id: "SAP_PY".into(),
        to: "PADDLE".into(),
    });
    let keys = |d: &fune_model::Design| {
        let safe = d.modes["SAFE"].joint.keys().map(ToString::to_string);
        let c = d.configurations["STOWED"].joint.keys();
        safe.chain(c.map(ToString::to_string)).collect::<Vec<_>>()
    };
    assert_eq!(keys(&renamed), ["PADDLE", "PADDLE"]);
    assert!(keys(&with(set("SAP_PY", None))).is_empty());
    let copied = with(Op::CreateMode {
        id: "SAFE2".into(),
        label: None,
        description: None,
        copy_from: Some("SAFE".into()),
        fill: None,
    });
    assert_eq!(copied.modes["SAFE2"].joint, copied.modes["SAFE"].joint);
    assert_eq!(copied.modes["SAFE2"].joint["SAP_PY"], fixed(30.0));
}
