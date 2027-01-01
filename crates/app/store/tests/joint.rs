//! 部品ファイルの `[joint]` の書き込み: `[pose]` の次、`[mount_points.*]` の前の正規の位置に入り、
//! 新しく作ったファイルと同じ形で、`fune fmt` を通っても変わらず、外すと元のバイトに戻る。

use fune_model::design::{Joint, JointLaw, JointOverride, Mount, Part, Pose};
use fune_model::value::{Quantity, RangeValue, Vector3};
use fune_store::FileSet;
use fune_store::format::format_text;
use fune_store::read::design_of;
use fune_store::write::Edits;
use fune_store::write::joint::set_joint_override;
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

#[test]
fn the_drive_rate_limit_is_the_last_key() {
    let mut p = part();
    p.joint = Some(Joint {
        max_rate: Some(Quantity::new(0.5, "deg/s")),
        ..tracking()
    });
    let fresh = new_part_text(&p);
    let line = "unit = \"deg\" }\nmax_rate = { value = 0.5, unit = \"deg/s\" }\n";
    assert!(fresh.replace("  ", " ").contains(line), "{fresh}");
    assert_eq!(written(&new_part_text(&part()), p.joint.as_ref()), fresh);
    assert_eq!(format_text(FILE, &fresh).unwrap(), fresh);
}

/// 形態とモードの則の上書き: 部品の `[joint]` と同じ行の形で、ファイルの最後の見出しの表に入り、`fune fmt` で変わらず、
/// 読み直せて、外すと元のバイトに戻る。
#[test]
fn an_override_is_written_in_the_mode_and_the_configuration_file() {
    let over = JointOverride {
        law: JointLaw::Fixed,
        track: None,
        angle: Some(Quantity::new(30.0, "deg")),
    };
    let table = "\n[joint.SAP]\nlaw   = \"fixed\"\nangle = { value = 30.0, unit = \"deg\" }\n";
    for (file, plain) in [
        (
            "modes/SAFE.toml",
            "label = \"Safe\"\n\n[states]\nOBC = { state = \"on\" }\n\n[eclipse]\nOBC = { state = \"off\" }\n",
        ),
        (
            "configurations/STOWED.toml",
            "label = \"Stowed\"\n\n[pose.SAP]\nposition = { x = 1.0, y = 0.0, z = 0.0, unit = \"mm\" }\n",
        ),
        ("configurations/EMPTY.toml", "label = \"Empty\"\n"),
    ] {
        let write = |text: &str, over: Option<&JointOverride>| {
            let mut set = FileSet::new();
            set.insert(file, text);
            let mut edits = Edits::new(&set);
            set_joint_override(&mut edits, file, "SAP", over).unwrap();
            edits.files().get(file).unwrap().to_string()
        };
        let edited = write(plain, Some(&over));
        assert_eq!(edited, format!("{plain}{table}"), "{file}");
        assert_eq!(format_text(file, &edited).unwrap(), edited, "{file}");
        assert_eq!(write(&edited, None), plain, "{file}");

        let mut set = FileSet::new();
        set.insert("fune.toml", "[project]\nname = \"t\"\n");
        set.insert(file, edited);
        let d = design_of(&set);
        let read = d.modes.values().map(|m| &m.joint);
        let read = read.chain(d.configurations.values().map(|c| &c.joint));
        assert_eq!(read.map(|j| &j["SAP"]).collect::<Vec<_>>(), [&over]);
    }
}

/// 手で書かれたインライン表の上書きも外れ（ほかの部品の行は残り、空になれば `joint` ごと消える）、部品の名前の変更にも付いてくる。
#[test]
fn an_inline_override_is_removed_and_renamed_too() {
    let file = "modes/SAFE.toml";
    let remove = |text: &str| {
        let mut set = FileSet::new();
        set.insert(file, text);
        let mut edits = Edits::new(&set);
        set_joint_override(&mut edits, file, "SAP", None).unwrap();
        edits.files().get(file).unwrap().to_string()
    };
    for one in [
        "label = \"Safe\"\njoint = { SAP = { law = \"fixed\" } }\n",
        "label = \"Safe\"\n\n[joint]\nSAP = { law = \"fixed\" }\n",
    ] {
        assert_eq!(remove(one).trim_end(), "label = \"Safe\"", "{one}");
    }
    let left = remove("joint = { SAP = { law = \"fixed\" }, ARM = { law = \"fixed\" } }\n");
    assert!(!left.contains("SAP") && left.contains("ARM"), "{left}");
}
