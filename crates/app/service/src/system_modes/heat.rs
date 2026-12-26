//! 熱のモードごとの表示（部品の発熱と合計）。発熱の源は射影、台数と発熱の計算は解析が持つ。

use super::{mode_analysis_error, mode_values, unreadable_parts};
use crate::dto::ModeValuesView;
use crate::error::Result;
use fune_projection::malformed::checked_into;
use fune_projection::{Context, MissingInputs};
use sat_analysis::modes::{ModeDef, StateValues};
use sat_analysis::thermal::network::{ThermalModeLoads, ThermalModePart};
use sat_units::typed::{NamedKind, Power, Qty};
use std::collections::BTreeSet;

/// 発熱の源の部品と、書かれているのに読めない値を持つ部品。熱の設定が無ければどちらも空。
#[derive(Default)]
pub(super) struct HeatSources {
    parts: Vec<ThermalModePart>,
    unreadable: BTreeSet<String>,
}

impl HeatSources {
    /// 読めない値は `missing` に足す。
    pub(super) fn read(ctx: &Context<'_>, missing: &mut MissingInputs) -> Self {
        let Some(settings) = &ctx.design.analysis.thermal else {
            return Self::default();
        };
        let mut found = MissingInputs::new();
        let mut parts = checked_into(ctx, &mut found, |ctx, m| {
            fune_projection::thermal::heat_sources(ctx, settings, m)
        });
        let unreadable = unreadable_parts(&found);
        // 読めない値の部品は、残りの値だけで発熱を計算しない（割合が読めないと、RF 出力が消費電力を超える誤りになりうる）
        for part in parts.iter_mut().filter(|p| unreadable.contains(&p.id)) {
            part.power = StateValues::default();
        }
        missing.extend(found);
        Self { parts, unreadable }
    }

    /// 1 モードの値。読めない値の部品は（電力を空にしてあるので）値なしになり、合計も無しにする（読めた部品だけの部分和にしない）。
    pub(super) fn mode_values(&self, mode: ModeDef) -> Result<ModeValuesView> {
        let loads = ThermalModeLoads {
            mode,
            parts: self.parts.clone(),
        };
        let (parts, checks) = loads.evaluate_parts().map_err(mode_analysis_error)?;
        let values = parts
            .into_iter()
            .map(|(id, heat)| (id, heat.map(Qty::value)));
        let mut view = mode_values(values, Power::name(), &checks);
        if !self.unreadable.is_empty() {
            view.total = None;
        }
        Ok(view)
    }
}
