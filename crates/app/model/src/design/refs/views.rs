//! 参照の索引のうち、図の配置（`view/<図>.toml`）の手で引いた線（`[edge]`）のキーの参照元。
//! キーの読み取りは [`ViewEdgeKey`]（`design/view/key.rs`）だけが持ち、ここは当たるキーを集めるだけ。

use super::RefSite;
use crate::design::{Design, ViewEdgeKey};

impl Design {
    /// 図ごとに（図の ID 順）、キーが読めて `hit` に当たる線（キーの順）。読めないキーは触らない。
    pub(super) fn view_edge_refs(&self, hit: impl Fn(&ViewEdgeKey) -> bool) -> Vec<RefSite> {
        self.views
            .values()
            .flat_map(|v| {
                v.edge
                    .keys()
                    .filter(|key| ViewEdgeKey::parse(key).is_some_and(|k| hit(&k)))
                    .map(|key| RefSite::ViewEdge {
                        view: v.id.clone(),
                        key: key.clone(),
                    })
            })
            .collect()
    }
}
