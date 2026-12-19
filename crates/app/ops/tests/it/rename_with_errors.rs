//! 元から error のあるエンティティの名前の変更（`plan::renamed`）。適用前の error を新しい名前に写して比べるので、
//! 名前の変更だけでは拒まれず、名前の変更で増えた本当に新しい error は拒まれる。

use fune_model::check;
use fune_ops::{Op, OpError, plan};
use fune_store::{Snapshot, load};
use std::path::PathBuf;

fn snapshot() -> Snapshot {
    load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u")).unwrap()
}

/// 部品 GPS の取付先を存在しない部品にして、GPS に元から error がある設計。
fn with_broken_gps() -> Snapshot {
    let mut snap = snapshot();
    let path = "parts/aocs/GPS.toml";
    let text = snap
        .files
        .get(path)
        .unwrap()
        .replace("\"BUS_FRAME\"", "\"NOPE\"");
    snap.files.insert(path, text);
    snap.design = fune_store::read::design_of(&snap.files);
    snap
}

fn errors_of(design: &fune_model::Design) -> Vec<String> {
    check(design)
        .iter()
        .filter(|d| d.is_error())
        .map(|d| format!("{} {:?} {}", d.code, d.path(), d.message))
        .collect()
}

#[test]
fn an_entity_with_an_existing_error_can_be_renamed() {
    let snap = with_broken_gps();
    let before = errors_of(&snap.design);
    assert!(before.iter().any(|e| e.contains("GPS")), "{before:?}");
    let p = plan(
        &snap,
        &[Op::RenamePart {
            id: "GPS".into(),
            to: "GPS_A".into(),
        }],
    )
    .expect("the pre-existing error must not block the rename");
    let after = errors_of(&p.design);
    assert!(after.iter().any(|e| e.contains("GPS_A")), "{after:?}");
}

#[test]
fn a_rename_that_adds_a_new_error_is_still_rejected() {
    let snap = with_broken_gps();
    // 壊れた GPS の名前の変更と同時に、別の部品のポートを存在しないネットにする（本当に新しい error）
    let ops = [
        Op::RenamePart {
            id: "GPS".into(),
            to: "GPS_A".into(),
        },
        Op::SetPort {
            part: "STT".into(),
            port: "PWR".into(),
            net: Some("NOPE_NET".into()),
        },
    ];
    match plan(&snap, &ops) {
        Err(OpError::Rejected { diagnostics }) => {
            let paths: Vec<_> = diagnostics.iter().filter_map(|d| d.path()).collect();
            assert_eq!(paths, ["STT.PWR"], "{diagnostics:?}");
        }
        other => panic!(
            "expected rejection, got {:?}",
            other.map(|p| p.changes.len())
        ),
    }
}
/// 改名の連鎖で、別の部品が元の名前になり同じ種類の error を新しく起こしたら、元からあった error として通さない（#731）。
#[test]
fn a_chained_rename_does_not_hide_a_new_error_on_the_reused_name() {
    let snap = with_broken_gps();
    let ops = [
        Op::RenamePart {
            id: "GPS".into(),
            to: "GPS_A".into(),
        },
        Op::RenamePart {
            id: "STT".into(),
            to: "GPS".into(),
        },
        Op::Place {
            part: "GPS".into(),
            on: Some("NOPE".into()),
            point: None,
            position: None,
            orientation: None,
            configuration: None,
        },
    ];
    assert!(matches!(plan(&snap, &ops), Err(OpError::Rejected { .. })));
}

/// 部品の入れ替え（GPS→GPS_A、STT→GPS）でも、改名しないモード `GPS` の元からの error（存在しない部品 `NOPE` の行）は
/// 新しい error 扱いにならない。モード ID と部品 ID は別の種類で、部品の改名の写しはモードの診断に及ばない（PR #748）。
#[test]
fn a_part_swap_does_not_rewrite_the_diagnostics_of_a_same_named_mode() {
    let mut snap = with_broken_gps();
    snap.files.insert(
        "modes/GPS.toml",
        "label = \"Gps\"\n\n[states]\nNOPE = { state = \"on\" }\n",
    );
    snap.design = fune_store::read::design_of(&snap.files);
    let before = errors_of(&snap.design);
    assert!(
        before.iter().any(|e| e.contains("`NOPE` of mode `GPS`")),
        "{before:?}"
    );
    let ops = [
        Op::RenamePart {
            id: "GPS".into(),
            to: "GPS_A".into(),
        },
        Op::RenamePart {
            id: "STT".into(),
            to: "GPS".into(),
        },
    ];
    plan(&snap, &ops).expect("the unrelated mode's pre-existing error must not block the swap");
}

/// 連続した改名（GPS→GPS_A、GPS_A→GPS_B、STT→GPS_A）で、中間の名前 `GPS_A` を別の部品が引き継いで同じ種類の error を
/// 新しく起こしたら、元からあった error として通さない。診断の対象の ID も改名に沿って更新する（PR #748）。
#[test]
fn a_chain_through_an_intermediate_name_does_not_hide_a_new_error() {
    let snap = with_broken_gps();
    let ops = [
        Op::RenamePart {
            id: "GPS".into(),
            to: "GPS_A".into(),
        },
        Op::RenamePart {
            id: "GPS_A".into(),
            to: "GPS_B".into(),
        },
        Op::RenamePart {
            id: "STT".into(),
            to: "GPS_A".into(),
        },
        Op::Place {
            part: "GPS_A".into(),
            on: Some("NOPE".into()),
            point: None,
            position: None,
            orientation: None,
            configuration: None,
        },
    ];
    assert!(matches!(plan(&snap, &ops), Err(OpError::Rejected { .. })));
}

/// 部品の入れ替えで、改名しないモード `GPS` の行（キーが部品 `GPS`）の元からの error も、新しい error 扱いにならない。
/// モード ID と部品 ID が同じ文字列でも、書き換わるのは行キー（部品の側）だけ（PR #748）。
#[test]
fn a_part_swap_keeps_the_pre_existing_error_of_a_same_named_modes_row() {
    let mut snap = snapshot();
    snap.files.insert(
        "modes/GPS.toml",
        "label = \"Gps\"\n\n[states]\nGPS = { state = \"bogus\" }\n",
    );
    snap.design = fune_store::read::design_of(&snap.files);
    let before = errors_of(&snap.design);
    assert!(
        before.iter().any(|e| e.contains("state.unknown")),
        "{before:?}"
    );
    let ops = [
        Op::RenamePart {
            id: "GPS".into(),
            to: "GPS_A".into(),
        },
        Op::RenamePart {
            id: "STT".into(),
            to: "GPS".into(),
        },
    ];
    plan(&snap, &ops).expect("the mode row's pre-existing error must not block the swap");
}
