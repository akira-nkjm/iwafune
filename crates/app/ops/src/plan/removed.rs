//! 置き換える Op が、既にあるレコードから落としたキーの一覧（`fune case set` のような「全体を書く」Op の、書かなかった欄が
//! 黙って消えるのを知らせるため）。計画の結果（[`super::Plan`]・[`super::PlanSummary`]）に載り、CLI も HTTP も同じ一覧を返す。
//!
//! 見るのは、置き換える Op（[`replaces_record`]）が書き換えた既存のファイルだけ。新しく作るファイルや、キーを増やす・値を替えるだけの
//! 編集には何も載らない。キーの比べ方は `fune_store::write::removed`（TOML を読むのは store）。

use crate::op::Op;
use fune_store::FileSet;
use fune_store::write::removed::{dotted, has_path, removed_paths};
use serde::{Deserialize, Serialize};
use std::path::Path;
use ts_rs::TS;

/// 置き換えで消えたキー（ファイル 1 つ分）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RemovedKeys {
    /// ルートからの相対パス（`/` 区切り）
    pub path: String,
    /// 消えたキー（ファイルの順。入れ子は `target.altitude` のようにドットでつなぐ）
    pub keys: Vec<String>,
}

/// Op が既にあるレコードを丸ごと置き換える（書かなかった欄は消える）ものか。
/// **どの Op が置き換えるかの一覧はここだけ**。部品の値・フィールド・設定のように 1 つの欄だけを書く Op は含めない。
pub(super) fn replaces_record(op: &Op) -> bool {
    matches!(
        op,
        Op::SetCase { .. }
            | Op::SetSource { .. }
            | Op::SetHarness { .. }
            | Op::SetManeuver { .. }
            | Op::SetPhase { .. }
            | Op::SetConfiguration { .. }
            | Op::SetRequirement { .. }
            | Op::SetSequence { .. }
            | Op::ReplaceNet { .. }
            | Op::ReplaceAttribute { .. }
            | Op::ReplaceKind { .. }
            | Op::ImportTable { replace: true, .. }
    )
}

/// Op が部品・ネットを消し、図の配置（`view/`）からそのノードと線を刈り込むものか。
/// 配置は導出した見た目だけなので、消すのを拒まず黙って刈り込み、刈り込んだキーを計画の `removed` に載せる
/// （消した部品が配置に残って検査の `view.unknown_node` になるのを避け、プレビューにも出す）。
pub(super) fn prunes_views(op: &Op) -> bool {
    matches!(op, Op::RemovePart { .. } | Op::RemoveNet { .. })
}

/// 置き換えの途中で見つけた、消えたキー（ファイル 1 つ分）。キーは階層ごとに分けたパスのまま持つ
/// （キー自身にドットがあっても、最後に本文を引くときに階層と取り違えない）。
pub(super) struct Found {
    path: String,
    keys: Vec<Vec<String>>,
}

/// 置き換えの前後で、既存のファイルから消えたキー。`only_views` なら図の配置のファイルだけ見る
/// （部品・ネットを消す Op が、モードの行などの消えた行まで載せないため）。
pub(super) fn between(before: &FileSet, after: &FileSet, only_views: bool) -> Vec<Found> {
    let views = format!("{}/", fune_store::layout::VIEW_DIR);
    after
        .iter()
        .filter(|(path, _)| !only_views || path.starts_with(&views))
        .filter_map(|(path, now)| {
            let was = before.get(path).filter(|was| *was != now)?;
            let keys = removed_paths(was, now);
            (!keys.is_empty()).then(|| Found {
                path: path.to_owned(),
                keys,
            })
        })
        .collect()
}

/// 名前を変える Op でファイル名（`<ID>.toml`）が変わったとき、これまでに見つけた知らせのパスを新しいファイルへ付け替える
/// （付け替えないと、最後に本文を引けず知らせが消える）。`files` は Op を当てた後の本文。
pub(super) fn follow_rename(found: &mut [Found], op: &Op, files: &FileSet) {
    let Some((from, to)) = super::renamed::rename_of(op) else {
        return;
    };
    for f in found.iter_mut().filter(|f| files.get(&f.path).is_none()) {
        let path = Path::new(&f.path);
        if path.file_stem().and_then(|s| s.to_str()) != Some(from) {
            continue;
        }
        let renamed = path.with_file_name(format!(
            "{to}.{}",
            path.extension().and_then(|e| e.to_str()).unwrap_or("toml")
        ));
        let renamed = renamed.to_string_lossy().replace('\\', "/");
        if files.get(&renamed).is_some() {
            f.path = renamed;
        }
    }
}

/// 全部の Op を当てた後の本文で、まだ消えているキーだけに絞る（あとの Op が書き戻したキーは、消えたと言わない）。
/// 同じファイルの知らせは 1 つにまとめる。
pub(super) fn settled(found: Vec<Found>, finally: &FileSet) -> Vec<RemovedKeys> {
    let mut out: Vec<RemovedKeys> = Vec::new();
    for r in found {
        let Some(text) = finally.get(&r.path) else {
            continue;
        };
        let keys: Vec<String> = r
            .keys
            .iter()
            .filter(|k| !has_path(text, k))
            .map(|k| dotted(k))
            .collect();
        if keys.is_empty() {
            continue;
        }
        match out.iter_mut().find(|o| o.path == r.path) {
            Some(o) => {
                for k in keys {
                    if !o.keys.contains(&k) {
                        o.keys.push(k);
                    }
                }
            }
            None => out.push(RemovedKeys { path: r.path, keys }),
        }
    }
    out
}
