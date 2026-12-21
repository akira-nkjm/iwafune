//! `fune harness set` に打った引数 → `SetHarness`（`POST /ops/from_command` の `harness_set`）。
//! **ハーネスの旗の読み方はここだけ**（ポートは `text::port_from_text`、長さは `text::quantity_from_text`、ネットはカンマ区切り）。

use super::text::{given, list_from_text, port_from_text, quantity_from_text};
use crate::dto::HarnessSetText;
use crate::error::Result;
use fune_model::design::Harness;
use fune_ops::Op;

/// 打った引数 → `SetHarness`（前後の空白を除き、空の旗は書かない）。
pub fn harness_set_op(t: &HarnessSetText) -> Result<Op> {
    let text = |v: &Option<String>| given(v).map(str::to_owned);
    Ok(Op::SetHarness {
        harness: Harness {
            id: t.id.trim().into(),
            label: text(&t.label),
            from: port_from_text(&t.from)?,
            to: port_from_text(&t.to)?,
            nets: given(&t.nets)
                .map(list_from_text)
                .unwrap_or_default()
                .into_iter()
                .map(|n| n.as_str().into())
                .collect(),
            wire: given(&t.wire).map(Into::into),
            cores: t.cores,
            length: given(&t.length).map(quantity_from_text).transpose()?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_becomes_a_harness() {
        let t = HarnessSetText {
            id: "H1".into(),
            from: " PCDU.OUT3 ".into(),
            to: "RW_X.PWR".into(),
            nets: Some("5V, GND".into()),
            length: Some("0.35 m".into()),
            cores: Some(2),
            wire: Some("  ".into()),
            ..Default::default()
        };
        let Op::SetHarness { harness } = harness_set_op(&t).unwrap() else {
            panic!("not SetHarness");
        };
        assert_eq!(harness.nets.len(), 2);
        assert_eq!(harness.cores, Some(2));
        assert!(harness.wire.is_none());
        assert_eq!(harness.length.map(|q| q.unit), Some("m".to_owned()));
        let bad = HarnessSetText {
            from: "nodot".into(),
            ..t
        };
        assert!(harness_set_op(&bad).is_err());
    }
}
