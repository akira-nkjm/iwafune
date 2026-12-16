//! 図の配置（`view/<図>.toml`）の線のキー（`[edge]`）の名前の変更と、削除に伴う `[nodes]`・`[edge]` の刈り込み。
//! キーの読み書きは model の `ViewEdgeKey` だけが持ち、ここはそれを通して表のキーを書き換えるだけ。

use super::{Edits, rename_in};
use crate::error::StoreError;
use crate::layout;
use crate::write::doc::{drop_if_empty, table_opt};
use fune_model::design::{Referent, ViewEdgeKey};

/// 線のキー `key` に入っている部品かネットの名前を `from` から `to` に替える（読めないキーと、
/// 部品・ネット以外を指す参照は触らない。索引はそういう参照元を返さない）。
pub(super) fn rename_edge(
    edits: &mut Edits,
    view: &str,
    key: &str,
    referent: Referent,
    (from, to): (&str, &str),
) -> Result<(), StoreError> {
    let Some(parsed) = ViewEdgeKey::parse(key) else {
        return Ok(());
    };
    let renamed = match referent {
        Referent::Part(_) => parsed.with_part_renamed(from, to),
        Referent::Net(_) => parsed.with_net_renamed(from, to),
        _ => return Ok(()),
    };
    rename_in(
        edits,
        &layout::view_file(view),
        &["edge"],
        key,
        &renamed.to_string(),
    )
}

/// 削除された ID のノードを図の `[nodes]` から外す（空になった表は表ごと消す。ファイルは残す）。
pub(super) fn prune_node(edits: &mut Edits, view: &str, id: &str) -> Result<(), StoreError> {
    prune(edits, view, "nodes", id)
}

/// 削除された部品・ネットを通る線を図の `[edge]` から外す（空になった表は表ごと消す）。
pub(super) fn prune_edge(edits: &mut Edits, view: &str, key: &str) -> Result<(), StoreError> {
    prune(edits, view, "edge", key)
}

fn prune(edits: &mut Edits, view: &str, table: &str, key: &str) -> Result<(), StoreError> {
    edits.edit(&layout::view_file(view), |doc| {
        if let Some(t) = table_opt(doc, &[table]) {
            t.remove(key);
        }
        drop_if_empty(doc, &[table]);
        Ok(())
    })
}
