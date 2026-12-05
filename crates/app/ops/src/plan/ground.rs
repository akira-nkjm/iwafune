//! 地上局（`conditions/ground/<ID>.toml`）の Op の解釈。足す・消す・名前を変える。値の書き換えは設定の書き込み（`SetSetting`）。
//! 消すときは、通信の解析の `stations` に挙げられているか（ここで拒む）、要求の判定のキーが名指していれば（`removal` の表が拒む）拒む（`stations` が空なら全局を使うので、
//! どの局も参照されていない）。名前の変更は、`stations` と要求の判定のキーを書き換える。

use super::ids::{Record, new_id, require};
use super::removal::{Removal, refuse};
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::{GroundStationSettings, Referent};
use fune_model::value::Quantity;
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::{ground, refs};

/// 地上局を足す Op（`CreateGroundStation`）の欄。
pub(super) struct NewStation<'a> {
    pub id: &'a str,
    pub label: &'a Option<String>,
    pub latitude: &'a Option<Quantity>,
    pub longitude: &'a Option<Quantity>,
    pub altitude: &'a Option<Quantity>,
    pub min_elevation: &'a Option<Quantity>,
}

pub(super) fn create(edits: &mut Edits, design: &Design, new: NewStation) -> Result<(), OpError> {
    new_id(design, Record::Station, new.id)?;
    let station = GroundStationSettings {
        id: new.id.to_owned(),
        label: new.label.clone(),
        latitude: new.latitude.clone(),
        longitude: new.longitude.clone(),
        altitude: new.altitude.clone(),
        min_elevation: new.min_elevation.clone(),
        links: Default::default(),
    };
    Ok(edits.create(
        &layout::ground_file(new.id),
        ground::new_ground_text(&station)?,
    )?)
}

/// 地上局を消す。要求の判定のキーが名指していれば表（`removal`）が拒み、通信の解析の `stations` に挙げられていればここで拒む。
pub(super) fn remove(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    require(design, Record::Station, id)?;
    refuse(design, Removal::Station, id)?;
    if !design.references(Referent::Station(id)).is_empty() {
        return Err(OpError::invalid(format!(
            "Ground station `{id}` is listed in `stations` of analysis/comm.toml and cannot be deleted. \
             Remove it from analysis.comm.stations first (fune set analysis.comm.stations …)"
        )));
    }
    edits.remove(&layout::ground_file(id))?;
    Ok(())
}

pub(super) fn rename(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    require(design, Record::Station, id)?;
    new_id(design, Record::Station, to)?;
    // 要求の判定のキー（`margin:<回線>@<局>`・`link_closes:<局>`）は名前の変更で書き換わる（`refs::rename_station`）
    Ok(refs::rename_station(edits, design, id, to)?)
}
