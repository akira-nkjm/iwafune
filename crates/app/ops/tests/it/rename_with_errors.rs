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

/// モードの入れ替え（count→count_A、SAFE→count）で、診断の文の定型語（`active must be at most count` の `count`）は
/// ID ではないので書き換えない。対象のパス（`modes.count.GPS`）が改名に沿って替わるので、元の名前を引き継いだ別のモードの
/// error とは、パスで区別できる（PR #748）。
#[test]
fn a_mode_swap_does_not_rewrite_the_fixed_words_of_a_message() {
    let mut snap = snapshot();
    snap.files.insert(
        "modes/count.toml",
        "label = \"Count\"\n\n[states]\nGPS = { state = \"on\", active = 2 }\n",
    );
    snap.design = fune_store::read::design_of(&snap.files);
    let before = errors_of(&snap.design);
    assert!(
        before
            .iter()
            .any(|e| e.contains("mode.active") && e.contains("at most count")),
        "{before:?}"
    );
    let ops = [
        Op::RenameMode {
            id: "count".into(),
            to: "count_A".into(),
        },
        Op::RenameMode {
            id: "SAFE".into(),
            to: "count".into(),
        },
    ];
    plan(&snap, &ops).expect("the renamed mode's pre-existing error must not block the swap");
}

/// モードの入れ替えで、元の名前を引き継いだモードに同じ文の error が新しく起きたら、元からあった error として通さない。
#[test]
fn a_mode_swap_still_rejects_the_same_error_on_the_reused_name() {
    let mut snap = snapshot();
    snap.files.insert(
        "modes/count.toml",
        "label = \"Count\"\n\n[states]\nGPS = { state = \"on\", active = 2 }\n",
    );
    snap.design = fune_store::read::design_of(&snap.files);
    let ops = [
        Op::RenameMode {
            id: "count".into(),
            to: "count_A".into(),
        },
        Op::RenameMode {
            id: "SAFE".into(),
            to: "count".into(),
        },
        Op::SetModeStates {
            cells: vec![fune_ops::ModeCell {
                mode: "count".into(),
                part: "GPS".into(),
                state: Some("on".into()),
                duty: Default::default(),
                active: Some(2),
                spare_state: None,
                eclipse: false,
            }],
        },
    ];
    match plan(&snap, &ops) {
        Err(OpError::Rejected { diagnostics }) => assert!(
            diagnostics
                .iter()
                .any(|d| d.code == "mode.active" && d.path().as_deref() == Some("modes.count.GPS")),
            "{diagnostics:?}"
        ),
        other => panic!(
            "expected rejection, got {:?}",
            other.map(|p| p.changes.len())
        ),
    }
}

/// 中間名を経由するモードの入れ替え（BROKEN→count、count→count_A、SAFE→count）でも、診断の文の定型語は書き換えない。
/// 元から error のあるモード BROKEN の最初の改名先 `count` を後の改名が引き継ぐが、対象のパスが改名に沿って替わるので
/// 区別できる（PR #748）。
#[test]
fn a_swap_through_an_intermediate_name_keeps_the_fixed_words_of_a_message() {
    let mut snap = snapshot();
    snap.files.insert(
        "modes/BROKEN.toml",
        "label = \"Broken\"\n\n[states]\nGPS = { state = \"on\", active = 2 }\n",
    );
    snap.design = fune_store::read::design_of(&snap.files);
    let before = errors_of(&snap.design);
    assert!(
        before
            .iter()
            .any(|e| e.contains("mode.active") && e.contains("at most count")),
        "{before:?}"
    );
    plan(&snap, &intermediate_swap(Vec::new()))
        .expect("the renamed mode's pre-existing error must not block the swap");
}

/// 同じ改名の列で、`count` を引き継いだモード（元の SAFE）に同じ文の error が新しく起きたら拒む。
#[test]
fn a_swap_through_an_intermediate_name_still_rejects_the_same_error_on_the_reused_name() {
    let mut snap = snapshot();
    snap.files.insert(
        "modes/BROKEN.toml",
        "label = \"Broken\"\n\n[states]\nGPS = { state = \"on\", active = 2 }\n",
    );
    snap.design = fune_store::read::design_of(&snap.files);
    let ops = intermediate_swap(vec![Op::SetModeStates {
        cells: vec![fune_ops::ModeCell {
            mode: "count".into(),
            part: "GPS".into(),
            state: Some("on".into()),
            duty: Default::default(),
            active: Some(2),
            spare_state: None,
            eclipse: false,
        }],
    }]);
    match plan(&snap, &ops) {
        Err(OpError::Rejected { diagnostics }) => assert!(
            diagnostics
                .iter()
                .any(|d| d.code == "mode.active" && d.path().as_deref() == Some("modes.count.GPS")),
            "{diagnostics:?}"
        ),
        other => panic!(
            "expected rejection, got {:?}",
            other.map(|p| p.changes.len())
        ),
    }
}

/// BROKEN→count、count→count_A、SAFE→count の改名の列（と、その後の Op）。
fn intermediate_swap(then: Vec<Op>) -> Vec<Op> {
    let mut ops = vec![
        Op::RenameMode {
            id: "BROKEN".into(),
            to: "count".into(),
        },
        Op::RenameMode {
            id: "count".into(),
            to: "count_A".into(),
        },
        Op::RenameMode {
            id: "SAFE".into(),
            to: "count".into(),
        },
    ];
    ops.extend(then);
    ops
}

/// 改名の列のあとで旧名を作成操作（コピー元つき）が再利用しても、新しいモードの同じ error を元からあったものとして通さない
/// （PR #748）。BROKEN→count→count_A のあと、`count_A` から新しい `BROKEN` を作る。
#[test]
fn a_create_that_reuses_an_old_name_does_not_hide_a_new_error() {
    let mut snap = snapshot();
    snap.files.insert(
        "modes/BROKEN.toml",
        "label = \"Broken\"\n\n[states]\nGPS = { state = \"on\", active = 2 }\n",
    );
    snap.design = fune_store::read::design_of(&snap.files);
    let ops = [
        Op::RenameMode {
            id: "BROKEN".into(),
            to: "count".into(),
        },
        Op::RenameMode {
            id: "count".into(),
            to: "count_A".into(),
        },
        Op::CreateMode {
            id: "BROKEN".into(),
            label: None,
            description: None,
            copy_from: Some("count_A".into()),
            fill: None,
        },
    ];
    match plan(&snap, &ops) {
        Err(OpError::Rejected { diagnostics }) => {
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.code == "mode.active"
                        && d.path().as_deref() == Some("modes.BROKEN.GPS")),
                "{diagnostics:?}"
            )
        }
        other => panic!(
            "expected rejection, got {:?}",
            other.map(|p| p.changes.len())
        ),
    }
}

/// 部品 `mount` の固定の接尾辞 `.mount` を、強制置換で書き換えない（`mount.mount` は `mount_A.mount`）。
/// 元から error のある部品の `mount→mount_A`、別の部品 `STT→mount` の入れ替えは通る（PR #748）。
#[test]
fn a_forced_replacement_keeps_the_fixed_suffix_of_a_mount_path() {
    let mut snap = snapshot();
    let text = snap
        .files
        .get("parts/aocs/GPS.toml")
        .unwrap()
        .replace("\"BUS_FRAME\"", "\"NOPE\"");
    snap.files.insert("parts/aocs/mount.toml", text);
    snap.design = fune_store::read::design_of(&snap.files);
    let before = errors_of(&snap.design);
    assert!(
        before.iter().any(|e| e.contains("mount.mount")),
        "{before:?}"
    );
    let ops = [
        Op::RenamePart {
            id: "mount".into(),
            to: "mount_A".into(),
        },
        Op::RenamePart {
            id: "STT".into(),
            to: "mount".into(),
        },
    ];
    plan(&snap, &ops).expect("the renamed part's pre-existing error must not block the swap");
}

/// 1 つの診断の文に改名した ID が何度も現れるモード `of`（部品 `GPS` の状態の名前が `state`）。
/// 文は「State `<state>` of `GPS` is not in the kind (…)」。
fn with_repeated_ids(state: &str) -> Snapshot {
    let mut snap = snapshot();
    snap.files.insert(
        "modes/of.toml",
        format!("label = \"Of\"\n\n[states]\nGPS = {{ state = \"{state}\" }}\n"),
    );
    snap.design = fune_store::read::design_of(&snap.files);
    let before = errors_of(&snap.design);
    assert!(
        before
            .iter()
            .any(|e| e.contains("state.unknown") && e.contains(state)),
        "{before:?}"
    );
    snap
}

/// 定型語と同じ綴りのモード 2 つ（`of`・`kind`）を改名する列。文の中の出現は合わせて 13 回以上になる。
fn rename_fixed_words(snap: &mut Snapshot) -> Vec<Op> {
    snap.files.insert(
        "modes/kind.toml",
        "label = \"Kind\"\n\n[states]\nGPS = { state = \"on\" }\n",
    );
    snap.design = fune_store::read::design_of(&snap.files);
    [("of", "of_A"), ("kind", "kind_A")]
        .map(|(id, to)| Op::RenameMode {
            id: id.into(),
            to: to.into(),
        })
        .to_vec()
}

/// 改名した ID が 1 つの文に何度現れても、元からある error を新しい error 扱いにしない（#756）。
#[test]
fn a_message_that_repeats_the_renamed_ids_does_not_block_the_rename() {
    let mut snap = with_repeated_ids(&["of kind"; 7].join(" "));
    let ops = rename_fixed_words(&mut snap);
    plan(&snap, &ops).expect("the pre-existing error must not block the renames");
}

/// 同じ改名のあと、旧名で新しく作ったモードの同じ文の error は、出現の数によらず新しい error として拒む（#756）。
#[test]
fn a_create_on_a_reused_name_is_rejected_even_if_the_message_repeats_the_ids() {
    let mut snap = with_repeated_ids(&["of kind"; 7].join(" "));
    let mut ops = rename_fixed_words(&mut snap);
    ops.push(Op::CreateMode {
        id: "of".into(),
        label: None,
        description: None,
        copy_from: Some("of_A".into()),
        fill: None,
    });
    match plan(&snap, &ops) {
        Err(OpError::Rejected { diagnostics }) => {
            let paths: Vec<_> = diagnostics.iter().filter_map(|d| d.path()).collect();
            assert_eq!(paths, ["modes.of.GPS"], "{diagnostics:?}");
        }
        other => panic!(
            "expected rejection, got {:?}",
            other.map(|p| p.changes.len())
        ),
    }
}
