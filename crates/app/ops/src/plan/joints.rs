//! 部品の関節 `[joint]` と、形態とモードの則の上書き `[joint.<部品>]` の Op の解釈。
//! 上書きのキーが関節を持つ部品であること・則の値は、適用後の `check`（`ref.part`・`joint.*`）が見る。

use super::ids::{Record, found};
use super::parts::existing_file;
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::provenance::keep_provenance;
use fune_model::design::{Joint, JointOverride, JointOverrideSite};
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::{joint::set_joint_override, part as wpart, refs};

/// 関節 `[joint]` を書く（`joint` が None なら外し、上書きも消す）。値と単位が変わらない量は出典を保つ。
pub(super) fn set(
    edits: &mut Edits,
    design: &Design,
    part: &str,
    joint: Option<&Joint>,
) -> Result<(), OpError> {
    let file = existing_file(design, part)?;
    if joint.is_none() {
        refs::forget_joint(edits, design, part)?;
    }
    let old = design.parts.get(part).and_then(|p| p.joint.as_ref());
    let kept = joint.map(|new| old.map_or_else(|| new.clone(), |old| keep_provenance(old, new)));
    Ok(wpart::set_joint(edits, &file, kept.as_ref())?)
}

/// 則の上書きを書く（`over` が None なら消す。無ければ拒む）。値と単位が変わらない量は出典を保つ。
pub(super) fn set_override(
    edits: &mut Edits,
    design: &Design,
    part: &str,
    site: &JointOverrideSite,
    over: Option<&JointOverride>,
) -> Result<(), OpError> {
    found(design.parts.get(part), Record::Part, part)?;
    let (file, joints, place) = match site {
        JointOverrideSite::Configuration(id) => {
            let c = found(
                design.configurations.get(id.as_str()),
                Record::Configuration,
                id,
            )?;
            let place = format!("configuration `{id}`");
            (layout::configuration_file(id), &c.joint, place)
        }
        JointOverrideSite::Mode(id) => {
            let m = found(design.modes.get(id.as_str()), Record::Mode, id)?;
            (layout::mode_file(id), &m.joint, format!("mode `{id}`"))
        }
    };
    let old = joints.get(part);
    if over.is_none() && old.is_none() {
        return Err(OpError::not_found(format!(
            "Joint override of part `{part}` in {place}"
        )));
    }
    let kept = over.map(|new| old.map_or_else(|| new.clone(), |old| keep_provenance(old, new)));
    Ok(set_joint_override(edits, &file, part, kept.as_ref())?)
}
