//! 元から error のあるエンティティの名前の変更で、診断の対象のパスは型付きの ID だけを写す
//! （取付点名・モードの行キー・カタログ品の再利用。PR #748）。

use fune_model::design::{CatalogField, Pose};
use fune_model::value::Quaternion;
use fune_ops::{ModeCell, Op, OpError, plan};
use fune_store::{Snapshot, load};
use std::path::PathBuf;

fn snapshot() -> Snapshot {
    load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u")).unwrap()
}

fn reread(snap: &mut Snapshot) {
    snap.design = fune_store::read::design_of(&snap.files);
}

fn rejected(result: Result<fune_ops::Plan, OpError>, code: &str, path: &str) {
    match result {
        Err(OpError::Rejected { diagnostics }) => assert!(
            diagnostics
                .iter()
                .any(|d| d.code == code && d.path().as_deref() == Some(path)),
            "{diagnostics:?}"
        ),
        other => panic!(
            "expected rejection, got {:?}",
            other.map(|p| p.changes.len())
        ),
    }
}

fn swap_gps() -> Vec<Op> {
    vec![
        Op::RenamePart {
            id: "GPS".into(),
            to: "GPS_A".into(),
        },
        Op::RenamePart {
            id: "STT".into(),
            to: "GPS".into(),
        },
    ]
}

/// 取付点の名前は型付きの ID ではないので、部品の改名で書き換えない。部品 `GPS` の取付点 `GPS` の既存の姿勢 error は、
/// 改名のあと部品 `GPS_A` の取付点 `GPS` のもの。入れ替えで `GPS` になった部品の取付点 `GPS_A` の新しい error は拒む。
#[test]
fn a_mount_point_name_is_not_rewritten_by_a_part_rename() {
    let mut snap = snapshot();
    let text = format!(
        "{}\n[mount_points.GPS]\norientation = {{ w = 2.0, x = 0.0, y = 0.0, z = 0.0 }}\n",
        snap.files.get("parts/aocs/GPS.toml").unwrap()
    );
    snap.files.insert("parts/aocs/GPS.toml", text);
    reread(&mut snap);
    let mut ops = swap_gps();
    plan(&snap, &ops).expect("the pre-existing pose error must not block the swap");
    ops.push(Op::SetMountPoint {
        part: "GPS".into(),
        point: "GPS_A".into(),
        pose: Some(Pose {
            position: None,
            orientation: Some(Quaternion {
                w: 2.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
        }),
    });
    rejected(
        plan(&snap, &ops),
        "pose.quaternion_norm",
        "GPS.mount_points.GPS_A",
    );
}

/// 改名しないモード `GPS` の行キー `GPS`（部品 ID と同じ綴り）の既存の error を、部品の入れ替えのあと、新しいモード `GPS_A` の
/// 行 `GPS` の同じ文の error として通さない。モードの側は改名していないので、パスのモード ID は書き換えない。
#[test]
fn a_part_swap_does_not_rewrite_the_mode_id_of_a_row_path() {
    let mut snap = snapshot();
    snap.files.insert(
        "modes/GPS.toml",
        "label = \"Gps\"\n\n[states]\nGPS = { state = \"on\", active = 2 }\n",
    );
    reread(&mut snap);
    let mut ops = swap_gps();
    plan(&snap, &ops).expect("the mode row's pre-existing error must not block the swap");
    ops.push(Op::CreateMode {
        id: "GPS_A".into(),
        label: None,
        description: None,
        copy_from: Some("GPS".into()),
        fill: None,
    });
    ops.push(Op::SetModeStates {
        cells: vec![ModeCell {
            mode: "GPS_A".into(),
            part: "GPS".into(),
            state: Some("on".into()),
            duty: Default::default(),
            active: Some(2),
            spare_state: None,
            eclipse: false,
        }],
    });
    rejected(plan(&snap, &ops), "mode.active", "modes.GPS_A.GPS");
}

/// カタログ品の改名のあと、旧名を作成が再利用して同じ文の error を起こしたら、元からあった error として通さない。
#[test]
fn a_catalog_create_that_reuses_an_old_name_does_not_hide_a_new_error() {
    let mut snap = snapshot();
    let text = snap
        .files
        .get("catalog/fss_60.toml")
        .unwrap()
        .replace("ds_vendor", "NOPE_SRC");
    snap.files.insert("catalog/fss_60.toml", text);
    reread(&mut snap);
    let rename = Op::RenameCatalogItem {
        from: "fss_60".into(),
        to: "fss_61".into(),
    };
    plan(&snap, std::slice::from_ref(&rename))
        .expect("the pre-existing error must not block the rename");
    let ops = [
        rename,
        Op::CreateCatalogItem {
            id: "fss_60".into(),
            kind: "sun_sensor".into(),
            label: None,
            label_en: None,
            maturity: None,
            copy_from_part: None,
            dir: None,
        },
        Op::SetCatalogField {
            item: "fss_60".into(),
            field: CatalogField::Source(Some("NOPE_SRC".into())),
        },
    ];
    rejected(plan(&snap, &ops), "ref.source", "local/fss_60");
}

/// 形態の `pose.<部品>` の部品 ID は型付きの ID。部品を改名しても、形態の既存の姿勢 error を新しい error 扱いして拒まない。
/// 形態 ID は改名していないので、形態のパスの `STOWED` は書き換えない。
#[test]
fn a_configuration_pose_row_follows_a_part_rename() {
    let mut snap = snapshot();
    let text = snap
        .files
        .get("configurations/STOWED.toml")
        .unwrap()
        .replace(
            "w = 0.0, x = 0.0, y = 0.0, z = 1.0",
            "w = 2.0, x = 0.0, y = 0.0, z = 0.0",
        );
    snap.files.insert("configurations/STOWED.toml", text);
    reread(&mut snap);
    let ops = vec![Op::RenamePart {
        id: "SAP_PY".into(),
        to: "SAP_PY_A".into(),
    }];
    plan(&snap, &ops).expect("the pre-existing configuration pose error must not block the rename");
}

/// カタログ品の入れ替えで、対象のパス（`local/fss_60`）で区別できる既存の error の文は書き換えない。カタログ品 `local/fss_60` の
/// 種別が、同じ綴りの未定義の種別 `local/fss_60` のとき、種別の参照は改名しないので文は元のまま残る。
#[test]
fn a_catalog_swap_keeps_a_same_spelled_kind_in_the_message() {
    let mut snap = snapshot();
    let text = snap
        .files
        .get("catalog/fss_60.toml")
        .unwrap()
        .replace("\"sun_sensor\"", "\"local/fss_60\"");
    snap.files.insert("catalog/fss_60.toml", text.clone());
    snap.files.insert(
        "catalog/fss_other.toml",
        text.replace("local/fss_60", "sun_sensor"),
    );
    reread(&mut snap);
    assert!(
        fune_model::check(&snap.design).iter().any(|d| d.is_error()
            && d.path().as_deref() == Some("local/fss_60")
            && d.message.contains("`local/fss_60`")),
        "{:?}",
        fune_model::check(&snap.design)
    );
    let ops =
        [("fss_60", "fss_61"), ("fss_other", "fss_60")].map(|(from, to)| Op::RenameCatalogItem {
            from: from.into(),
            to: to.into(),
        });
    plan(&snap, &ops).expect("the pre-existing error must not block the swap");
}
