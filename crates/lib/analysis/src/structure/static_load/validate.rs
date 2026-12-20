//! 準静的荷重の入力の検査（荷重倍数・重心の高さが有限、ID の重複、許容値の取付先）。

use super::*;
use crate::spec::{ensure_non_negative, ensure_positive};
use std::collections::BTreeSet;

pub(super) fn validate(input: &StaticLoadInput) -> Result<(), AnalysisError> {
    if input.cases.is_empty() {
        return Err(AnalysisError::InvalidInput("No load cases".to_owned()));
    }
    ensure_positive("Safety factor", input.safety_factor())?;
    if input
        .interfaces
        .iter()
        .any(StaticLoadInterface::has_ultimate)
    {
        ensure_positive("Ultimate safety factor", input.ultimate_factor())?;
    }
    for i in &input.interfaces {
        if let Some(count) = i.fastener_count {
            ensure_positive("Fastener count", f64::from(count))?;
        }
        for allow in i
            .yield_limits()
            .into_iter()
            .chain(i.ultimate_limits())
            .flatten()
        {
            ensure_positive("Interface allowable", allow)?;
        }
    }
    for it in &input.items {
        ensure_non_negative(&format!("Mass of part {}", it.id), it.mass.value())?;
        if let Some(h) = it.cg_height {
            ensure_finite(&format!("cg_height of part {}", it.id), h.value())?;
        }
    }
    validate_cases_and_ids(input)
}

/// 荷重倍数が有限、部品の ID が重複しない、許容値の取付先・部品が入力に在ることを確かめる。
fn validate_cases_and_ids(input: &StaticLoadInput) -> Result<(), AnalysisError> {
    for c in &input.cases {
        ensure_finite(&format!("Axial load factor of case {}", c.id), c.axial)?;
        ensure_finite(&format!("Lateral load factor of case {}", c.id), c.lateral)?;
    }
    let mut seen = BTreeSet::new();
    for it in &input.items {
        if !seen.insert(it.id.as_str()) {
            return Err(AnalysisError::InvalidInput(format!(
                "Part {} appears more than once (its mass would be counted twice)",
                it.id
            )));
        }
    }
    for it in &input.items {
        if it.id == LAUNCH_VEHICLE_MOUNT {
            return Err(AnalysisError::InvalidInput(format!(
                "A part cannot be named {LAUNCH_VEHICLE_MOUNT}: the name is reserved for the launch vehicle"
            )));
        }
        if let Some(m) = it.mount.as_deref()
            && !seen.contains(m)
        {
            return Err(AnalysisError::InvalidInput(format!(
                "Part {} is mounted on {m}, which is not a listed part (leave `mount` out for the launch vehicle)",
                it.id
            )));
        }
    }
    for i in &input.interfaces {
        let part_ok = i.part.as_deref().is_none_or(|p| {
            input
                .items
                .iter()
                .any(|it| it.id == p && it.mount == i.mount)
        });
        let mount_ok = input.items.iter().any(|it| it.mount == i.mount);
        if !(mount_ok && part_ok) {
            return Err(AnalysisError::InvalidInput(format!(
                "The interface allowable for {}{} matches no part mounted there",
                super::mount_label(i.mount.as_deref()),
                i.part
                    .as_deref()
                    .map_or_else(String::new, |p| format!(" (part {p})"))
            )));
        }
    }
    Ok(())
}

fn ensure_finite(name: &str, v: f64) -> Result<(), AnalysisError> {
    if v.is_finite() {
        Ok(())
    } else {
        Err(AnalysisError::InvalidInput(format!(
            "{name} must be finite ({v})"
        )))
    }
}
