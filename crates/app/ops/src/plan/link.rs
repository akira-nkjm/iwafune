//! 通信の回線（`analysis/comm.toml` の `[link.<名前>]`）の Op の解釈。足す・消す・名前を変える。値の書き換えは設定の書き込み
//! （`SetSetting`）。足すときは読み込める最小の 3 つ（向き・部品・帯域）を書く。部品・帯域の実在は最後の検査（`ref.part`・`ref.band`）が見る。
//! 消すときは、要求の判定のキーが名指していれば拒む（`data_downlink` がその回線なら外す）。名前の変更はそのキーも書き換える。

use super::ids::{Record, new_id, require};
use super::removal::{Removal, refuse};
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::LinkDirection;
use fune_model::value::Quantity;
use fune_store::Edits;
use fune_store::write::{link, refs};

/// 通信の回線を足す（読み込める最小の 3 つ。部品・帯域の実在は最後の検査が見る）。
pub(super) fn create(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    direction: LinkDirection,
    part: &str,
    band: &str,
    data_rate: Option<&Quantity>,
) -> Result<(), OpError> {
    new_id(design, Record::Link, id)?;
    for (what, value) in [("part", part), ("band", band)] {
        if value.trim().is_empty() {
            return Err(OpError::invalid(format!("The {what} of the link is empty")));
        }
    }
    Ok(link::create_link(
        edits, id, direction, part, band, data_rate,
    )?)
}

/// 通信の回線を消す。要求の判定のキーが名指していれば表（`removal`）が拒む。
pub(super) fn remove(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    require(design, Record::Link, id)?;
    refuse(design, Removal::Link, id)?;
    link::remove_link(edits, id)?;
    Ok(())
}

pub(super) fn rename(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    require(design, Record::Link, id)?;
    new_id(design, Record::Link, to)?;
    Ok(refs::rename_link(edits, design, id, to)?)
}
