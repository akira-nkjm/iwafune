//! 形態（`configurations/<ID>.toml`）の Op の解釈。足す・見出しを書く・消す・名前を変える・部品の姿勢の上書きを消す。
//! 形態の中への配置は部品の配置と同じ `Op::Place`（`configuration` つき）で、`parts::place` が [`place_in`] を呼ぶ。
//! 部品の存在・`[pose.<部品>]` のキーが部品であることは適用後の `check`（`ref.part`）が見る。

use super::ids::{Record, absent, file_absent, found, new_id, writable_id};
use super::records::remove;
use super::removal::{Removal, refuse};
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::{Configuration, Pose};
use fune_model::value::{Quaternion, Vector3};
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::records::{CONFIGURATION_SECTIONS, write_record_with_sections};
use fune_store::write::refs;

/// 形態を足す（同じ ID があれば拒む）。
pub(super) fn create(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    heading: [&Option<String>; 3],
) -> Result<(), OpError> {
    absent(design, Record::Configuration, id)?;
    file_absent(
        edits,
        Record::Configuration,
        id,
        &layout::configuration_file(id),
    )?;
    set_heading(edits, design, id, heading)
}

/// 形態を消す（参照されていれば表 `removal` が拒む）。
pub(super) fn remove_configuration(
    edits: &mut Edits,
    design: &Design,
    id: &str,
) -> Result<(), OpError> {
    refuse(design, Removal::Configuration, id)?;
    remove(
        edits,
        design,
        Record::Configuration,
        id,
        &layout::configuration_file(id),
    )
}

pub(super) fn rename(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    existing(design, id)?;
    new_id(design, Record::Configuration, to)?;
    Ok(refs::rename_configuration(edits, design, id, to)?)
}

fn existing<'a>(design: &'a Design, id: &str) -> Result<&'a Configuration, OpError> {
    found(design.configurations.get(id), Record::Configuration, id)
}

/// 形態のファイルを今のまま（部品ごとの姿勢の表も含めて）書き直す。
fn rewrite(edits: &mut Edits, c: &Configuration) -> Result<(), OpError> {
    Ok(write_record_with_sections(
        edits,
        &layout::configuration_file(c.id.as_str()),
        c,
        CONFIGURATION_SECTIONS,
    )?)
}

/// 見出し（`label`・`label_en`・`description`。この順）を書く。あれば今の `[pose.*]` を残し、無ければ作る。
pub(super) fn set_heading(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    [label, label_en, description]: [&Option<String>; 3],
) -> Result<(), OpError> {
    writable_id(design, Record::Configuration, id)?;
    let mut c = design
        .configurations
        .get(id)
        .cloned()
        .unwrap_or_else(|| Configuration {
            id: id.into(),
            ..Configuration::default()
        });
    c.label = label.clone();
    c.label_en = label_en.clone();
    c.description = description.clone();
    rewrite(edits, &c)
}

/// 形態の中への配置の中身（`Op::Place` の `configuration` つきの欄）。
pub(super) struct Placement<'a> {
    pub part: &'a str,
    pub on: Option<&'a str>,
    pub point: Option<&'a str>,
    pub position: &'a Option<Vector3>,
    pub orientation: &'a Option<Quaternion>,
}

/// 形態の `[pose.<部品>]` へ姿勢を書く（部品の `[pose]` は変えない）。取付先・取付点は部品の取付のまま変えられない
/// （書かれていれば部品の取付と同じであること）。取付の無い部品（根）の姿勢は機体座標での姿勢で、これも書ける。
pub(super) fn place_in(
    edits: &mut Edits,
    design: &Design,
    configuration: &str,
    p: &Placement,
) -> Result<(), OpError> {
    let current = existing(design, configuration)?;
    let part = found(design.parts.get(p.part), Record::Part, p.part)?;
    let base_on = part.mount.as_ref().map(|m| m.on.as_str());
    let base_point = part.mount.as_ref().and_then(|m| m.point.as_deref());
    let differs = |given: Option<&str>, base: Option<&str>| given.is_some_and(|g| Some(g) != base);
    if differs(p.on, base_on) || differs(p.point, base_point) {
        let base = match (base_on, base_point) {
            (Some(on), Some(point)) => format!("on `{on}`, point `{point}`"),
            (Some(on), None) => format!("on `{on}`"),
            (None, _) => "none, a root of the vehicle".to_owned(),
        };
        return Err(OpError::invalid(format!(
            "A configuration overrides only the pose of part `{}`, not its mount (base mount: {base}). Change the mount without --configuration",
            p.part
        )));
    }
    if p.position.is_none() && p.orientation.is_none() {
        return Err(OpError::invalid(
            "Give a position or an orientation for the pose in the configuration (to go back to the base pose, remove the override)",
        ));
    }
    let mut c = current.clone();
    c.pose.insert(
        p.part.into(),
        Pose {
            position: p.position.clone(),
            orientation: p.orientation.clone(),
        },
    );
    rewrite(edits, &c)
}

/// 形態での部品の姿勢の上書きを消す（無ければ拒む）。
pub(super) fn unset_pose(
    edits: &mut Edits,
    design: &Design,
    configuration: &str,
    part: &str,
) -> Result<(), OpError> {
    let mut c = existing(design, configuration)?.clone();
    if c.pose.remove(part).is_none() {
        return Err(OpError::not_found(format!(
            "Pose override of part `{part}` in configuration `{configuration}`"
        )));
    }
    rewrite(edits, &c)
}
