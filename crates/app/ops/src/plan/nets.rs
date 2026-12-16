//! ネット（`nets/<ID>.toml`）の Op の解釈: 足す・丸ごと置き換える・欄を 1 つ書く・消す。名前の変更は `renames`。
//! 消すときは、部品のポート・ハーネス・図の配置からも外す（`fune_store::write::refs::forget_net`）。

use super::ids::{Record, found, new_id, require};
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::{Net, NetField};
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::{entities, refs};

pub(super) fn create(edits: &mut Edits, design: &Design, net: &Net) -> Result<(), OpError> {
    new_id(design, Record::Net, net.id.as_str())?;
    Ok(edits.create(
        &layout::net_file(net.id.as_str()),
        entities::new_net_text(net),
    )?)
}

/// ネットの性質を丸ごと置き換える（`net.id` が対象）。
pub(super) fn update(edits: &mut Edits, design: &Design, net: &Net) -> Result<(), OpError> {
    require(design, Record::Net, net.id.as_str())?;
    Ok(entities::write_net(
        edits,
        &layout::net_file(net.id.as_str()),
        net,
    )?)
}

/// ネットのフィールドを 1 つ書く（ほかの行は触らない）。
pub(super) fn set_field(
    edits: &mut Edits,
    design: &Design,
    net: &str,
    field: &NetField,
) -> Result<(), OpError> {
    require(design, Record::Net, net)?;
    Ok(entities::set_net_field(
        edits,
        &layout::net_file(net),
        field,
    )?)
}

pub(super) fn remove(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    found(design.nets.get(id), Record::Net, id)?;
    refs::forget_net(edits, design, id)?;
    edits.remove(&layout::net_file(id))?;
    Ok(())
}
