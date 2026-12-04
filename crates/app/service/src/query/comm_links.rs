//! 通信の回線 → 表示（名前順。`GET /design` の `links`）。

use crate::dto::LinkView;
use fune_model::Resolved;
use fune_model::design::{AnalysisSystem, Design};
use fune_model::path::SettingPath;
use fune_model::value::quantity_to_text;
use fune_projection::{Context, MissingInputs, comm::link_data_rate};
use sat_units::typed::{DataRate, NamedKind};

/// 通信の回線の一覧（名前順。通信の設定が無ければ空）。
pub(crate) fn links(design: &Design, resolved: &Resolved) -> Vec<LinkView> {
    let ctx = Context::bare(design, resolved);
    design
        .analysis
        .comm
        .iter()
        .flat_map(|c| c.links.iter())
        .map(|(id, l)| LinkView {
            id: id.clone(),
            direction: l.direction,
            part: l.part.clone(),
            band: l.band.clone(),
            band_name: fune_model::display_name::band_name(design, &l.band),
            data_rate: link_data_rate(&ctx, id, l, "Transceiver values", &mut MissingInputs::new())
                .map(|q| crate::units::quantity_auto(q.value(), DataRate::name())),
            data_rate_override: l.data_rate.as_ref().map(quantity_to_text),
            file: fune_store::layout::analysis_file(AnalysisSystem::Comm),
            group: SettingPath::analysis(&["comm", "link", id]).to_string(),
        })
        .collect()
}
