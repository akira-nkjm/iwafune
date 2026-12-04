//! 取付の許容荷重の編集。CLI と HTTP が入力を共有する。

use super::text::{given, invalid, quantity_from_text};
use crate::dto::MountLoadText;
use crate::error::Result;
use fune_model::design::MountLoad;
use fune_ops::Op;

/// 締結本数と許容値の文字列を `SetMountLoad` にする。
pub fn mount_load_op(t: &MountLoadText) -> Result<Op> {
    let count = given(&t.fastener_count)
        .map(|text| {
            text.parse()
                .map_err(|_| invalid("Fastener count must be a positive integer"))
        })
        .transpose()?;
    let quantity = |text| given(text).map(quantity_from_text).transpose();
    let load = MountLoad {
        fastener_count: count,
        allowable_shear: quantity(&t.allowable_shear)?,
        allowable_tension: quantity(&t.allowable_tension)?,
        allowable_moment: quantity(&t.allowable_moment)?,
        ultimate_shear: quantity(&t.ultimate_shear)?,
        ultimate_tension: quantity(&t.ultimate_tension)?,
        ultimate_moment: quantity(&t.ultimate_moment)?,
    };
    let empty = load == MountLoad::default();
    if t.rm != empty {
        return Err(invalid(
            "Give one or more mount load fields, or use --rm by itself",
        ));
    }
    Ok(Op::SetMountLoad {
        part: t.part.trim().to_owned(),
        load: (!t.rm).then_some(load),
    })
}
