//! 承知済みの組（`analysis/structure.toml` の `[[acknowledged]]`）の Op の解釈。足す・取り消す。
//! 部品と形態の実在・理由があること・干渉の組が別々の部品であることは、ここで先に確かめる（適用後の `check` も同じ内容を見る）。
//! 部品・形態の名前の変更は参照の索引（`RefSite::Acknowledged*`）が書き換える。

use super::ids::{Record, require};
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::{AcknowledgedFinding, AnalysisSystem, FindingKind};
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::acknowledged;

/// 承知済みの組を足す（同じ組・同じ形態があれば理由を書き換える）。
pub(super) fn acknowledge(
    edits: &mut Edits,
    design: &Design,
    finding: FindingKind,
    first: &str,
    second: &str,
    configuration: Option<&str>,
    reason: &str,
) -> Result<(), OpError> {
    let entry = AcknowledgedFinding {
        finding,
        first: first.to_owned(),
        second: second.to_owned(),
        configuration: configuration.map(str::to_owned),
        reason: reason.trim().to_owned(),
    };
    validate(design, &entry)?;
    if entry.reason.is_empty() {
        return Err(OpError::invalid("An acknowledged pair needs a reason"));
    }
    let file = layout::analysis_file(AnalysisSystem::Structure);
    Ok(acknowledged::acknowledge(edits, &file, &entry)?)
}

/// 承知を取り消す（無ければ拒む）。
pub(super) fn unacknowledge(
    edits: &mut Edits,
    finding: FindingKind,
    first: &str,
    second: &str,
    configuration: Option<&str>,
) -> Result<(), OpError> {
    let target = AcknowledgedFinding {
        finding,
        first: first.to_owned(),
        second: second.to_owned(),
        configuration: configuration.map(str::to_owned),
        reason: String::new(),
    };
    let file = layout::analysis_file(AnalysisSystem::Structure);
    if !acknowledged::unacknowledge(edits, &file, &target)? {
        return Err(OpError::not_found(format!(
            "Acknowledged {finding} pair `{first}` / `{second}`{}",
            configuration
                .map(|c| format!(" in configuration `{c}`"))
                .unwrap_or_default()
        )));
    }
    Ok(())
}

/// 部品と形態が実在し、干渉の組が別々の部品であること。
fn validate(design: &Design, entry: &AcknowledgedFinding) -> Result<(), OpError> {
    for part in [&entry.first, &entry.second] {
        require(design, Record::Part, part)?;
    }
    if let Some(c) = &entry.configuration {
        require(design, Record::Configuration, c)?;
    }
    if entry.finding == FindingKind::Interference && entry.first == entry.second {
        return Err(OpError::invalid(format!(
            "An overlap is between two different parts, but both are `{}`",
            entry.first
        )));
    }
    Ok(())
}
