//! フェーズ（`phases/<ID>.toml`）の Op の解釈。足す・書く・消す・名前を変える・軌道と姿勢則の値を書く・ケースのフェーズを書く。
//! 参照（モード・ケースのフェーズ）の実在は適用後の `check` が見る（消したフェーズをケースが指していれば拒まれる）。

use super::ids::{Record, absent, file_absent, found, new_id, writable_id};
use super::records::remove;
use super::removal::{Removal, refuse};
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::{Case, Phase};
use fune_model::value::SettingValue;
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::records::{PHASE_SECTIONS, write_record, write_record_with_sections};
use fune_store::write::{entities, refs};

/// フェーズを足す（同じ ID があれば拒む）。
pub(super) fn create(edits: &mut Edits, design: &Design, phase: &Phase) -> Result<(), OpError> {
    absent(design, Record::Phase, phase.id.as_str())?;
    file_absent(
        edits,
        Record::Phase,
        phase.id.as_str(),
        &layout::phase_file(phase.id.as_str()),
    )?;
    set_phase(edits, design, phase)
}

/// フェーズを消す（ケースの `phase` が指していれば表 `removal` が拒む）。
pub(super) fn remove_phase(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    refuse(design, Removal::Phase, id)?;
    remove(edits, design, Record::Phase, id, &layout::phase_file(id))
}

pub(super) fn rename(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    existing_phase(design, id)?;
    new_id(design, Record::Phase, to)?;
    Ok(refs::rename_phase(edits, design, id, to)?)
}

/// フェーズの軌道の上書き（`[orbit]`）を丸ごと消す。
pub(super) fn unset_orbit(edits: &mut Edits, design: &Design, phase: &str) -> Result<(), OpError> {
    let current = existing_phase(design, phase)?;
    rewrite(
        edits,
        Phase {
            orbit: None,
            ..current.clone()
        },
    )
}

fn existing_phase<'a>(design: &'a Design, id: &str) -> Result<&'a Phase, OpError> {
    found(design.phases.get(id), Record::Phase, id)
}

/// 今のフェーズをそのまま（軌道と姿勢則の表も含めて）書き直す。
fn rewrite(edits: &mut Edits, p: Phase) -> Result<(), OpError> {
    Ok(write_record_with_sections(
        edits,
        &layout::phase_file(p.id.as_str()),
        &p,
        PHASE_SECTIONS,
    )?)
}

/// 設計の軌道を、フェーズの `[orbit]` へ丸ごと写す。
pub(super) fn copy_phase_orbit(
    edits: &mut Edits,
    design: &Design,
    phase: &str,
) -> Result<(), OpError> {
    let current = existing_phase(design, phase)?;
    let Some(orbit) = design.conditions.orbit.clone() else {
        return Err(OpError::invalid(
            "The design has no orbit (conditions/orbit.toml) to copy",
        ));
    };
    rewrite(
        edits,
        Phase {
            orbit: Some(orbit),
            ..current.clone()
        },
    )
}

/// フェーズのモードの姿勢則の上書きを丸ごと消す（モードを指したとき、無ければ拒む）。`mode` が None なら全モード分を消す。
pub(super) fn unset_phase_law(
    edits: &mut Edits,
    design: &Design,
    phase: &str,
    mode: Option<&str>,
) -> Result<(), OpError> {
    let mut p = existing_phase(design, phase)?.clone();
    let Some(mode) = mode else {
        p.law.clear();
        return rewrite(edits, p);
    };
    if p.law.remove(mode).is_none() {
        return Err(OpError::not_found(format!(
            "Attitude law override of mode `{mode}` in phase `{phase}`"
        )));
    }
    rewrite(edits, p)
}

/// フェーズを書く。軌道（`orbit`）と姿勢則（`law`）が空なら、今のフェーズのものを残す（見出しの欄だけを書き換える
/// `fune phase set` と GUI の編集がこれを使う。軌道と姿勢則の値は `SetPhaseField` で書く）。
pub(super) fn set_phase(edits: &mut Edits, design: &Design, p: &Phase) -> Result<(), OpError> {
    let id = p.id.as_str();
    writable_id(design, Record::Phase, id)?;
    let current = design.phases.get(id);
    let merged = Phase {
        orbit: p
            .orbit
            .clone()
            .or_else(|| current.and_then(|c| c.orbit.clone())),
        law: if p.law.is_empty() {
            current.map(|c| c.law.clone()).unwrap_or_default()
        } else {
            p.law.clone()
        },
        ..p.clone()
    };
    Ok(write_record_with_sections(
        edits,
        &layout::phase_file(id),
        &merged,
        PHASE_SECTIONS,
    )?)
}

/// `orbit.<キー>` か `law.<モード>.<キー>` の値を 1 つ書く（先頭がそれ以外なら拒む）。
pub(super) fn set_phase_field(
    edits: &mut Edits,
    design: &Design,
    phase: &str,
    path: &str,
    value: Option<&SettingValue>,
) -> Result<(), OpError> {
    existing_phase(design, phase)?;
    let keys: Vec<String> = path.split('.').map(str::to_owned).collect();
    let min = match keys.first().map(String::as_str) {
        Some("orbit") => 2,
        Some("law") => 3,
        _ => {
            return Err(OpError::invalid(format!(
                "`{path}` is not a phase field path (it must start with orbit. or law.<mode>.)"
            )));
        }
    };
    if keys.len() < min || keys.iter().any(String::is_empty) {
        return Err(OpError::invalid(format!(
            "`{path}` is not a phase field path (orbit.<key> or law.<mode>.<key>)"
        )));
    }
    Ok(entities::set_setting(
        edits,
        &layout::phase_file(phase),
        &keys,
        value,
    )?)
}

/// ケースの `phase` だけを書き換える（ケースのファイルを値に合わせる。ほかの欄は今のまま）。
pub(super) fn set_case_phase(
    edits: &mut Edits,
    design: &Design,
    case: &str,
    phase: Option<&str>,
) -> Result<(), OpError> {
    let current = found(design.cases.get(case), Record::Case, case)?;
    let updated = Case {
        phase: phase.map(Into::into),
        ..current.clone()
    };
    Ok(write_record(edits, &layout::case_file(case), &updated)?)
}

/// ケースの `epoch` の文字列が解析と同じ読み方（`Epoch::parse`）で読めること。読めなければ拒む
/// （`fune case set-epoch` と同じ。`SetCaseEpoch` と、`epoch` を書く `SetRecordField` の両方が通る）。
pub(super) fn check_case_epoch(text: &str) -> Result<(), OpError> {
    sat_astro::time::Epoch::parse(text)
        .map(drop)
        .map_err(|e| OpError::invalid(format!("Cannot read the case epoch `{text}` ({e})")))
}

/// ケースの `epoch` だけを書き換える（ほかの欄はそのまま）。
pub(super) fn set_case_epoch(
    edits: &mut Edits,
    design: &Design,
    case: &str,
    epoch: Option<&str>,
) -> Result<(), OpError> {
    let current = found(design.cases.get(case), Record::Case, case)?;
    if let Some(text) = epoch {
        check_case_epoch(text)?;
    }
    let updated = Case {
        epoch: epoch.map(str::to_owned),
        ..current.clone()
    };
    Ok(write_record(edits, &layout::case_file(case), &updated)?)
}
