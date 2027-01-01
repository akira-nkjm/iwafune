//! 編集の関数。**書き込みは [`apply`] だけ**（Op の列を fune-ops で計画・適用する）。CLI のコマンドも GUI の操作も Op にしてここを呼ぶ。
//! 人が打つ値の文字列（`"620 g"`）を属性の型に合わせて Op にするのも、属性定義を見る必要があるのでここで行う。
//!
//! | モジュール | 打った文字列 → Op |
//! |---|---|
//! | `text` | `fune set`・`fune unset`・`fune setting set|unset` のパスと値（[`set_op`]・[`unset_op`]）と、値の読み方 |
//! | `record_field` | `fune set|unset <集まり>.<ID>.<欄>` のレコードの欄 1 つ（`SetRecordField`。ケースのフェーズと時刻は `SetCasePhase`・`SetCaseEpoch`） |
//! | `catalog` | `fune catalog add|set|unset`・`fune catalog source add`・`add-local`（[`catalog_add_op`]・[`catalog_source_add_op`]・[`catalog_local_add_op`]） |
//! | `command` | 名詞のコマンドの引数（[`command_ops`]。`fune net set|unset`・`fune part place`・`fune mode set|unset`） |
//! | `configuration` | `fune configuration add\|set\|unset-pose` の引数（[`configuration_op`]・[`unset_pose_op`]。逆の向きは `query::configurations`） |
//! | `defs` | `fune attr add`・`fune kind add` |
//! | `eclipse` | 季節解析の代表サンプルから新しい解析ケースの SetCase を作る |
//! | `geometry_cases` | 軌道のミッション幾何の最悪の日（太陽距離の最大・最小、地球距離の最大）から `epoch` を持つ解析ケースの SetCase を作る・更新する |
//! | `sun_distance` | 太陽を回る軌道の近日点・遠日点から新しい解析ケースの SetCase を作る |
//! | `requirement` | `fune requirement add\|set` の引数（[`requirement_op`]。逆の向きは `query::requirements`） |
//! | `maneuver` | `fune maneuver add\|set` の引数（[`maneuver_op`]。逆の向きは `query::maneuvers`） |
//! | `phase` | `fune phase add\|set\|set-field` と `fune case set-phase` の引数（[`phase_op`]・[`phase_field_op`]・[`case_phase_op`]。逆の向きは `query::phases`） |
//! | `ground` | `fune ground add` の引数（[`ground_add_op`]） |
//! | `link` | `fune link add` の引数（[`link_add_op`]） |
//! | `case` | `fune case set` の引数（[`case_set_op`]。ケースを丸ごと書く `SetCase`） |
//! | `source` | `fune source set` の引数（[`source_set_op`]。出典の種類・配布の区分を読む） |
//! | `harness` | `fune harness set` の引数（[`harness_set_op`]。ポート・ネット・長さを読む） |
//! | `table` | `fune table import` の引数と OEM の本文（[`table_import_op`]） |
//! | `project` | `fune project set\|unset` の引数（[`project_field_op`]） |
//! | `group` | `fune part mv|add` の置き先 `aocs/RW`（[`group_target`]。ID の列に読む） |
//! | `thermal` | 熱の結合・表面材・面の割合の下書き（[`thermal_set_ops`]。`fune set|unset analysis.thermal.…` と同じ `SetSetting` の列） |
//! | `joint` | `fune part joint` の引数（[`joint_op`]。関節 `[joint]` を丸ごと書く `SetJoint`） |
//! | `place` | `fune part place` の取付・位置・姿勢（[`place_op`]。姿勢の角度 `--rotation` は [`rotation_from_text`]）と、機体座標での配置（`--body-pos`・`POST /parts/{id}/place_body`） |

use crate::diff;
use crate::dto::{ApplyRequest, ApplyResult, ChangedFile, FileChangeKind, InitResult};
use crate::error::{Result, ServiceError};
use crate::workspace::{Workspace, op_error, store_error, with_excerpt};
use fune_model::design::Revision;
use fune_ops::{ApplyOptions, Op};
use fune_store::FileSet;
use std::path::{Component, Path, PathBuf};

mod case;
mod catalog;
mod command;
mod configuration;
mod defs;
mod eclipse;
mod geometry_cases;
mod ground;
mod group;
mod harness;
mod joint;
mod link;
mod maneuver;
mod mount_load;
pub use mount_load::mount_load_op;
mod phase;
mod place;
mod project;
mod record_field;
#[cfg(test)]
mod record_roundtrip;
mod requirement;
mod source;
mod sun_distance;
mod table;
mod text;
mod thermal;
mod window;

pub use case::case_set_op;
pub use catalog::{catalog_add_op, catalog_item_ref, catalog_local_add_op, catalog_source_add_op};
pub use command::{
    command_ops, duty_from_text, mode_duration_op, mode_move_op, mode_set_op, mode_timing_op,
    net_set_ops, net_unset_op, sequence_set_op,
};
pub use configuration::{configuration_op, unset_pose_op};
pub use defs::{
    attr_add_op, attr_replace_op, kind_add_op, kind_replace_op, port_template_from_text,
};
pub use eclipse::case_from_eclipse_op;
pub use fune_ops::{to_cli, to_cli_script};
pub use geometry_cases::{cases_from_geometry_ops, cases_from_geometry_with_revision};
pub use ground::ground_add_op;
pub use group::group_target;
pub use harness::harness_set_op;
pub use joint::joint_op;
pub use link::link_add_op;
pub use maneuver::maneuver_op;
pub use phase::{
    case_epoch_op, case_phase_op, copy_orbit_op, phase_field_op, phase_op, unset_law_op,
    unset_orbit_op,
};
pub use place::{place_body, place_body_mounted_op, place_body_op, place_op, rotation_from_text};
pub use project::project_field_op;
pub use requirement::requirement_op;
pub use source::source_set_op;
pub use sun_distance::case_from_sun_distance_op;
pub use table::table_import_op;
pub use text::{
    SetText, UnsetText, bool_from_text, list_from_text, maturity, net_kind, pair_from_text,
    points_from_text, port_from_text, quantity_from_text, quaternion_from_text, vector_from_text,
    xy_from_text,
};
pub use thermal::thermal_set_ops;
pub use window::{maneuver_window_op, maneuver_window_with_revision};

/// 人が打った値の文字列 → Op（`fune set`・`fune catalog set`・`POST /ops/from_text`）。
/// `item` があればカタログ品の値かフィールド（`SetCatalogValue`・`SetCatalogField`）、無ければ部品の値・フィールドか設定
/// （`SetValue`・`SetField`・`SetSetting`）、`<集まり>.<ID>.<欄>`（`cases.hot.beta`・`requirements.R1.constraint.value` など）ならレコードの欄 1 つ（`SetRecordField`など。`record_field`）。値の型は属性定義・設定の今の型から決める（`ops` があれば、それを書き込まずに
/// 当てた設計の定義と型。同じ編集で作る属性の値を読むため）。
pub fn set_op(ws: &Workspace, t: &SetText) -> Result<Op> {
    match &t.item {
        Some(item) => catalog::catalog_set_op(ws, item, t),
        None => match record_field::record_path(ws, &t.path, &t.ops)? {
            // レコードの欄 1 つ（`<集まり>.<ID>.<欄>`。同じ ID の部品があれば部品のパス）
            Some((kind, id, field)) => {
                record_field::record_field_op(kind, &id, &field, Some(&t.value))
            }
            None => text::param_set_op(ws, t),
        },
    }
}

/// 人が打った消す先のパス → Op（`fune unset`・`fune catalog unset`・`POST /ops/unset_from_text`）。
/// `item` があれば `UnsetCatalogValue`・`SetCatalogField`（空）、無ければ `UnsetValue`・`SetField`（空）・`SetSetting`（消す）。
pub fn unset_op(ws: &Workspace, t: &UnsetText) -> Result<Op> {
    match &t.item {
        Some(item) => catalog::catalog_unset_op(ws, item, &t.path),
        None => match record_field::record_path(ws, &t.path, &[])? {
            Some((kind, id, field)) => record_field::record_field_op(kind, &id, &field, None),
            None => text::param_unset_op(&t.path),
        },
    }
}

/// Op の一括適用（`POST /ops`）。全部が通るか、何も書かないか。
pub fn apply(ws: &Workspace, req: &ApplyRequest) -> Result<ApplyResult> {
    let options = ApplyOptions {
        base_revision: req.base_revision.clone().map(Revision),
        dry_run: req.dry_run,
    };
    // 使えない状態の表は、読めない表と同じく書かない（単位と時刻の解釈は射影が持つ）
    let check_tables = fune_projection::orbit_table::check;
    let out = fune_ops::apply_with(ws.root(), &req.ops, &options, check_tables)
        .map_err(|e| op_error(ws, e))?;
    let changed = changed_files(&out.plan.changes);
    // 診断の抜粋は、変わったファイルの適用後の本文から取る
    let mut after = FileSet::new();
    fune_store::apply_changes(&mut after, &out.plan.changes);
    let diagnostics = out
        .plan
        .diagnostics
        .into_iter()
        .map(|d| with_excerpt(d, &after))
        .collect();
    Ok(ApplyResult {
        revision: if out.written {
            out.plan.revision.0
        } else {
            out.plan.base_revision.0.clone()
        },
        previous_revision: out.plan.base_revision.0,
        dry_run: !out.written,
        changed,
        diagnostics,
        removed: out.plan.removed,
        renamed: out.plan.renamed,
        cli: req.ops.iter().flat_map(fune_ops::to_cli).collect(),
    })
}

/// 変わったファイルの一覧（同じ本文の削除と新規の組は移動とみなす。1 つの削除は 1 つの新規の移動元にしかならない）。
pub(crate) fn changed_files(changes: &[fune_store::FileChange]) -> Vec<ChangedFile> {
    let mut out = Vec::new();
    let mut moved_from: Vec<&str> = Vec::new();
    for c in changes {
        let (kind, from) = match (&c.before, &c.after) {
            (None, Some(after)) => match changes.iter().find(|d| {
                d.after.is_none()
                    && d.before.as_ref() == Some(after)
                    && !moved_from.contains(&d.path.as_str())
            }) {
                Some(d) => {
                    moved_from.push(&d.path);
                    (FileChangeKind::Renamed, Some(d.path.clone()))
                }
                None => (FileChangeKind::Created, None),
            },
            (Some(_), None) => (FileChangeKind::Deleted, None),
            _ => (FileChangeKind::Modified, None),
        };
        let before = c.before.as_deref().unwrap_or_default();
        let after = c.after.as_deref().unwrap_or_default();
        out.push(ChangedFile {
            path: c.path.clone(),
            change: kind,
            diff: diff::unified(
                &c.path,
                if kind == FileChangeKind::Renamed {
                    after
                } else {
                    before
                },
                after,
            ),
            from,
        });
    }
    out.retain(|f| !(f.change == FileChangeKind::Deleted && moved_from.contains(&f.path.as_str())));
    out
}

/// 新しいプロジェクトを作る（`fune init [DIR] [--name NAME]`）。
///
/// - `target` があれば `base/target`（親ディレクトリも作る）、なければ `base` そのものをプロジェクトのルートにする。
/// - `name` がなければルートのディレクトリ名を使う（プロジェクト名として使えない名前なら、何も作らずに誤りにする）。
/// - 既にあるディレクトリは、`fune.toml` がなければ使う（雛形のうち既にあるファイルは上書きしない）。
/// - このコマンドが作ったディレクトリは、書き込みに失敗したら（空のものだけ）消す。
pub fn init(base: &Path, target: Option<&Path>, name: Option<&str>) -> Result<InitResult> {
    let dir = project_dir(base, target)?;
    let name = match name {
        Some(n) => n.to_owned(),
        None => derived_project_name(&dir)?,
    };
    create_project(&dir, |d| fune_store::project::init(d, &name))
}

/// 同梱のデモのプロジェクトを作る（`fune init [DIR] --demo`）。
///
/// ディレクトリの決め方と、失敗したときの後始末は [`init`] と同じ。プロジェクト名はデモのもの（`fune.toml` のまま）。
/// `fune.toml` が既にあるか、デモが書くファイルのどれかが既にあれば、何も書かずに誤りにする（上書きしない）。
pub fn init_demo(base: &Path, target: Option<&Path>) -> Result<InitResult> {
    let dir = project_dir(base, target)?;
    create_project(&dir, fune_store::demo::init)
}

/// `base/target`（なければ `base`）を、`.` と `..` を解いた絶対パスにする。
fn project_dir(base: &Path, target: Option<&Path>) -> Result<PathBuf> {
    let joined = match target {
        Some(t) => base.join(t),
        None => base.to_path_buf(),
    };
    clean_absolute(&joined)
}

/// `dir`（親も）を作り、`write` でファイルを書いて、結果を返す。失敗したら、このコマンドが作ったディレクトリは（空のものだけ）消す。
fn create_project(
    dir: &Path,
    write: impl FnOnce(&Path) -> std::result::Result<Vec<String>, fune_store::StoreError>,
) -> Result<InitResult> {
    let created_dirs = missing_ancestors(dir);
    std::fs::create_dir_all(dir)
        .map_err(|e| ServiceError::Store(format!("{}: {e}", dir.display())))?;
    let result = write(dir).map_err(store_error).and_then(|created| {
        let ws = Workspace::open(dir)?;
        Ok(InitResult {
            project: crate::query::project_info(&ws)?,
            created,
        })
    });
    if result.is_err() {
        // 深い方から、空のものだけ消す（`remove_dir` は空でなければ失敗するので、中身は消えない）
        for d in created_dirs.iter().rev() {
            let _ = std::fs::remove_dir(d);
        }
    }
    result
}

/// 絶対パスにして、`.` と `..` を文字の上で解く（まだ存在しないディレクトリにも使える）。
fn clean_absolute(path: &Path) -> Result<PathBuf> {
    let abs = std::path::absolute(path)
        .map_err(|e| ServiceError::Store(format!("{}: {e}", path.display())))?;
    let mut clean = PathBuf::new();
    for c in abs.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            other => clean.push(other),
        }
    }
    Ok(clean)
}

/// ディレクトリ名からプロジェクト名を決める。使えない名前は `--name` を促す誤りにする。
fn derived_project_name(dir: &Path) -> Result<String> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let usable = !name.trim().is_empty()
        && !name.contains(['"', '\\'])
        && !name.chars().any(char::is_control);
    if usable {
        Ok(name.to_owned())
    } else {
        Err(ServiceError::InvalidInput(format!(
            "Cannot use the directory name {name:?} as the project name; pass one with --name"
        )))
    }
}

/// まだ存在しない祖先ディレクトリ（浅い方から。`create_dir_all` が作るもの）。
fn missing_ancestors(dir: &Path) -> Vec<PathBuf> {
    let mut missing: Vec<PathBuf> = dir
        .ancestors()
        .take_while(|a| !a.as_os_str().is_empty() && !a.exists())
        .map(Path::to_path_buf)
        .collect();
    missing.reverse();
    missing
}

#[cfg(test)]
mod tests {
    use super::*;
    use fune_store::FileChange;

    fn change(path: &str, before: Option<&str>, after: Option<&str>) -> FileChange {
        FileChange {
            path: path.into(),
            before: before.map(Into::into),
            after: after.map(Into::into),
        }
    }

    /// 消した 1 つのファイルは、同じ内容の複数の新規のうち 1 つだけの移動元になる（残りは作成）。
    #[test]
    fn one_deleted_file_is_the_source_of_one_move_only() {
        let files = changed_files(&[
            change("old.toml", Some("x = 1\n"), None),
            change("a.toml", None, Some("x = 1\n")),
            change("b.toml", None, Some("x = 1\n")),
        ]);
        let kinds: Vec<_> = files.iter().map(|f| (f.path.as_str(), f.change)).collect();
        assert_eq!(
            kinds,
            [
                ("a.toml", FileChangeKind::Renamed),
                ("b.toml", FileChangeKind::Created)
            ]
        );
        assert_eq!(files[0].from.as_deref(), Some("old.toml"));
        assert_eq!(files[1].from, None);
        // 削除が 2 つなら、新規 2 つはそれぞれ別の削除から移る
        let two = changed_files(&[
            change("o1.toml", Some("x = 1\n"), None),
            change("o2.toml", Some("x = 1\n"), None),
            change("a.toml", None, Some("x = 1\n")),
            change("b.toml", None, Some("x = 1\n")),
        ]);
        let from: Vec<_> = two.iter().map(|f| f.from.as_deref()).collect();
        assert_eq!(from, [Some("o1.toml"), Some("o2.toml")]);
    }
}
