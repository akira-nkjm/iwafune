//! 取付の連鎖の上にある部品を、円錐の遮りの判定から除く規則（書かれた姿勢の判定と、関節の走査が共有する）。
//!
//! 祖先の箱を除くのは、担い手がその面に付き、箱が頂点を含むのが普通だから。頂点が書かれていて、箱の外にあるなら、
//! その理由が無いので判定する。頂点が書かれていなければ、既定の頂点（軸が自身の箱から出る点）は仮定なので、いつも除く。

use super::ConeCarrier;
use super::cone::{Cone, apex_inside};
use crate::structure::interference::obb::OrientedBox;
use crate::structure::interference::{InterferenceBox, on_mount_chain};

/// 頂点の位置によらず、いつも除く部品か（担い手の子孫と、頂点を書いていない担い手の祖先）。
pub(super) fn always_skips(c: &ConeCarrier, b: &InterferenceBox) -> bool {
    on_mount_chain(&c.id, &c.mount_ancestors, &b.id, &b.mount_ancestors)
        && !(c.apex.is_some() && c.mount_ancestors.contains(&b.id))
}

/// 円錐 `cone` と箱 `shape`（どちらも、判定する姿勢に動かしたもの）の組で、部品 `b` を除くか。
pub(super) fn skips(
    c: &ConeCarrier,
    cone: &Cone,
    b: &InterferenceBox,
    shape: &OrientedBox,
) -> bool {
    always_skips(c, b) || (c.mount_ancestors.contains(&b.id) && apex_inside(cone, shape))
}
