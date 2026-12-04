//! `analysis/power.toml` の `[albedo]` の検査: アルベドと反射光へのセルの感度は 0〜1。

use fune_model::design::{PowerAlbedoSettings, PowerSettings};
use fune_model::{Design, Severity};

fn range_errors(albedo: PowerAlbedoSettings) -> Vec<String> {
    let mut d = Design::default();
    d.analysis.power = Some(PowerSettings {
        albedo: Some(albedo),
        ..PowerSettings::default()
    });
    fune_model::check(&d)
        .into_iter()
        .filter(|x| x.severity == Severity::Error && x.code == "setting.range")
        .map(|x| x.message)
        .collect()
}

#[test]
fn albedo_and_response_must_be_fractions() {
    let ok = PowerAlbedoSettings {
        enabled: Some(true),
        value: Some(0.3),
        response: Some(1.0),
    };
    assert!(range_errors(ok).is_empty());
    let bad_value = PowerAlbedoSettings {
        value: Some(1.2),
        ..PowerAlbedoSettings::default()
    };
    assert_eq!(range_errors(bad_value).len(), 1);
    let bad_response = PowerAlbedoSettings {
        response: Some(-0.1),
        ..PowerAlbedoSettings::default()
    };
    assert_eq!(range_errors(bad_response).len(), 1);
}
