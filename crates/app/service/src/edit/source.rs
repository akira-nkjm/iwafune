//! `fune source set` に打った引数 → `SetSource`（`POST /ops/from_command` の `source_set`）。
//! **出典の種類・配布の区分の綴りを読むのはここだけ**（日付・SHA-256 の形は適用のときの検査が見る）。

use super::text::{given, invalid};
use crate::dto::SourceSetText;
use crate::error::Result;
use fune_model::design::{Distribution, Source, SourceKind};
use fune_ops::Op;

/// 打った引数 → `SetSource`（前後の空白を除き、空の旗は書かない）。
pub fn source_set_op(t: &SourceSetText) -> Result<Op> {
    let kind: SourceKind = t.kind.trim().parse().map_err(|_| {
        invalid(format!(
            "cannot read as source kind (placeholder / judgement / analysis / datasheet / measured): {}",
            t.kind.trim()
        ))
    })?;
    let distribution: Option<Distribution> = given(&t.distribution)
        .map(|d| {
            d.parse().map_err(|_| {
                invalid(format!(
                    "cannot read as distribution class (public / on_request / restricted): {d}"
                ))
            })
        })
        .transpose()?;
    let text = |v: &Option<String>| given(v).map(str::to_owned);
    Ok(Op::SetSource {
        source: Source {
            id: t.id.trim().into(),
            kind,
            label: text(&t.label),
            reference: text(&t.reference),
            revision: text(&t.revision),
            retrieved: text(&t.retrieved),
            sha256: text(&t.sha256),
            distribution,
            date: text(&t.date),
            by: text(&t.by),
            note: text(&t.note),
        },
        dir: text(&t.subdir),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_becomes_a_source() {
        let t = SourceSetText {
            id: " DS1 ".into(),
            kind: " datasheet ".into(),
            reference: Some(" doc-1 ".into()),
            distribution: Some("on_request".into()),
            note: Some("  ".into()),
            subdir: Some("datasheets".into()),
            ..Default::default()
        };
        let Op::SetSource { source, dir } = source_set_op(&t).unwrap() else {
            panic!("not SetSource");
        };
        assert_eq!(source.id.as_str(), "DS1");
        assert_eq!(source.kind, SourceKind::Datasheet);
        assert_eq!(source.reference.as_deref(), Some("doc-1"));
        assert_eq!(source.distribution, Some(Distribution::OnRequest));
        assert_eq!(source.note, None);
        assert_eq!(dir.as_deref(), Some("datasheets"));
        let bad = SourceSetText {
            kind: "guess".into(),
            ..t.clone()
        };
        assert!(source_set_op(&bad).is_err());
        let bad = SourceSetText {
            distribution: Some("secret".into()),
            ..t
        };
        assert!(source_set_op(&bad).is_err());
    }
}
