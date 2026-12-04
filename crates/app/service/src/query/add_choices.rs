//! 通信の回線・解析ケースを足すダイアログの選択肢（`GET /design` の `add_choices`）。
//! 部品の絞り込みは足りない入力の候補（`fixes`）と同じ関数、帯域の表示名はモデルから、熱の環境条件は設計の名前から取る。

use crate::dto::AddChoices;
use crate::fixes::parts_of_roles;
use fune_model::design::Design;
use fune_model::role::Role;
use fune_projection::Choice;

/// 回線・ケースを足すときの選択肢（どれも並びは名前の順）。
pub(crate) fn add_choices(design: &Design) -> AddChoices {
    let mut transceivers = parts_of_roles(design, &[Role::Transceiver]);
    transceivers.sort();
    AddChoices {
        transceivers,
        bands: design
            .comm_band_ids()
            .into_iter()
            .map(|id| Choice {
                value: id.to_owned(),
                label: fune_model::display_name::band_name(design, id),
                label_en: None,
            })
            .collect(),
        thermal_cases: design
            .analysis
            .thermal
            .iter()
            .flat_map(|t| t.cases.keys().cloned())
            .collect(),
    }
}
