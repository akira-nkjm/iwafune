//! 属性の値の書き込み（部品とカタログ品で共有）。状態ごとのセルを書くときの広げ方もここだけ。

use crate::error::OpError;
use fune_model::Design;
use fune_model::value::{Authored, Provenance, Scalar, Value};
use fune_store::Edits;
use fune_store::write::part as wpart;
use std::collections::BTreeMap;

/// 書き込み先（ファイル・今の値・状態の語彙・表示名）。
pub(super) struct AttrTarget<'a> {
    pub file: &'a str,
    /// 今書かれている値（部品なら上書き、カタログ品ならその値）
    pub current: Option<&'a Authored<Value>>,
    /// 種別の状態の語彙
    pub states: &'a [String],
    /// 診断の本文に出す名前（`RW_X`・`local/rw_10mNms`）
    pub owner: &'a str,
}

/// 属性の値を書く（`state` があれば状態ごとの値の 1 セル）。
pub(super) fn write_attr(
    edits: &mut Edits,
    design: &Design,
    target: AttrTarget,
    attr: &str,
    state: Option<&str>,
    value: &Value,
    from: Option<Provenance>,
) -> Result<(), OpError> {
    if design.attribute(attr).is_none() {
        return Err(OpError::not_found(format!(
            "Definition of attribute `{attr}` (add it with attr add first)"
        )));
    }
    let Some(state) = state else {
        let authored = Authored {
            value: value.clone(),
            from,
        };
        return Ok(wpart::set_attr(edits, target.file, attr, &authored)?);
    };
    let Value::Scalar(scalar) = value else {
        return Err(OpError::invalid("A per-state cell must hold a scalar"));
    };
    let cell = Authored {
        value: scalar.clone(),
        from,
    };
    match target.current.map(|a| (&a.value, &a.from)) {
        None | Some((Value::ByState(_), _)) => Ok(wpart::set_attr_state(
            edits,
            target.file,
            attr,
            state,
            &cell,
        )?),
        Some((Value::Scalar(constant), constant_from)) => {
            // どの状態でも同じ値 → 状態ごとの表に広げてから 1 セルを書き換える（書き換えない状態は出典も引き継ぐ）。
            let mut cells: BTreeMap<String, Authored<Scalar>> = target
                .states
                .iter()
                .map(|s| {
                    let kept = Authored {
                        value: constant.clone(),
                        from: constant_from.clone(),
                    };
                    (s.clone(), kept)
                })
                .collect();
            cells.insert(state.to_string(), cell);
            let value = Authored::bare(Value::ByState(cells));
            Ok(wpart::set_attr(edits, target.file, attr, &value)?)
        }
        Some((_, _)) => Err(OpError::invalid(format!(
            "`{}.{attr}` has a type that cannot vary by state",
            target.owner
        ))),
    }
}

/// 属性の値を消す（`state` があればそのセルだけ）。書かれていなければ NotFound。
pub(super) fn unset_attr(
    edits: &mut Edits,
    file: &str,
    owner: &str,
    attr: &str,
    state: Option<&str>,
) -> Result<(), OpError> {
    if wpart::unset_attr(edits, file, attr, state)? {
        Ok(())
    } else {
        Err(OpError::not_found(format!("Value of `{owner}.{attr}`")))
    }
}
