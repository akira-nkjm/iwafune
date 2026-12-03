//! 回線・ケースを足すダイアログの選択肢（`GET /design` の `add_choices`）。デモの設計の送受信機・帯域・熱の環境条件と一致する。
use fune_service::Workspace;
use std::path::Path;

#[test]
fn the_demo_offers_its_transceivers_bands_and_thermal_cases() {
    let ws =
        Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
            .unwrap();
    let view = fune_service::query::design_view(&ws).unwrap();
    let c = &view.add_choices;
    // 送受信機の役割の部品だけ（役割の無い部品や、アンテナは入らない）。ID の順
    assert_eq!(c.transceivers, ["STX", "UHF_TRX"]);
    // 地上局が性能を持つ帯域（重複なし。名前の順）
    assert_eq!(
        c.bands
            .iter()
            .map(|b| (b.value.as_str(), b.label.as_str()))
            .collect::<Vec<_>>(),
        [("s_band", "S band"), ("uhf", "UHF band")]
    );
    // 設計の熱の環境条件の名前の順
    let mut sorted = c.thermal_cases.clone();
    sorted.sort();
    assert_eq!(c.thermal_cases, sorted);
    assert!(
        c.thermal_cases.iter().any(|n| n == "hot"),
        "{:?}",
        c.thermal_cases
    );
}

/// 打ち上げ条件の `configuration` は、設計の形態（ID 順）を選択肢に持つ。選んで入れる欄なので、API が選択肢を返す。
#[test]
fn the_launch_configuration_setting_offers_the_designs_configurations() {
    let ws =
        Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
            .unwrap();
    let view = fune_service::query::design_view(&ws).unwrap();
    let setting = view
        .settings
        .iter()
        .find(|s| s.key == "conditions.launch.configuration")
        .expect("the key is listed even when it is not written");
    let ids: Vec<&str> = setting.choices.iter().map(|c| c.value.as_str()).collect();
    let expected: Vec<&str> = view.configurations.iter().map(|c| c.id.as_str()).collect();
    assert!(ids.contains(&"STOWED"), "{ids:?}");
    assert_eq!(ids, expected);
    // 形態を指さない欄は自由入力のまま
    let label = view
        .settings
        .iter()
        .find(|s| s.key == "conditions.launch.label")
        .unwrap();
    assert!(label.choices.is_empty());
}
