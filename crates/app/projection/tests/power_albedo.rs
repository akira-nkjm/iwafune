//! 電源のアルベド（`analysis.power.albedo`）の射影: オフ（書かない・`enabled = false`）は入力に何も足さない。
//! オンは書かれた値をそのまま渡し（既定値は解析が持つ）、既定のアルベドを持たない天体（火星）で値が無ければ不足入力にする。
//! 熱のケースのアルベドは読まない。

use fune_model::Design;
use fune_model::design::{CentralBodyKind, PowerAlbedoSettings};
use fune_projection::{Context, MissingInputs, power};
use std::path::Path;

fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

fn with_albedo(mut d: Design, a: Option<PowerAlbedoSettings>) -> Design {
    d.analysis.power.as_mut().expect("power settings").albedo = a;
    d
}

/// 太陽電池の組と、その射影の不足入力のパス。
fn array(d: &Design) -> (sat_analysis::power::solar::SolarArray, Vec<String>) {
    let resolved = fune_model::resolve(d);
    let ctx = Context::new(d, &resolved, None).unwrap();
    let mut m = MissingInputs::new();
    let array = power::solar_array(&ctx, &mut m);
    (array, m.into_vec().iter().map(|x| x.path.clone()).collect())
}

#[test]
fn off_adds_nothing_and_on_passes_written_values() {
    for a in [
        None,
        Some(PowerAlbedoSettings::default()),
        Some(PowerAlbedoSettings {
            enabled: Some(false),
            value: Some(0.4),
            response: Some(0.5),
        }),
    ] {
        let d = with_albedo(demo(), a);
        assert!(array(&d).0.albedo.is_none());
    }
    let on = PowerAlbedoSettings {
        enabled: Some(true),
        value: Some(0.25),
        response: None,
    };
    let (built, missing) = array(&with_albedo(demo(), Some(on)));
    assert!(missing.is_empty(), "{missing:?}");
    let a = built.albedo.expect("the option is on");
    assert_eq!(a.value.map(|v| v.value()), Some(0.25));
    assert!(a.response.is_none());
    // 値を書かなければ None のまま（既定値は解析が決める）。熱のケースのアルベド（0.25・0.35）は使わない
    let on = PowerAlbedoSettings {
        enabled: Some(true),
        ..PowerAlbedoSettings::default()
    };
    let a = array(&with_albedo(demo(), Some(on)))
        .0
        .albedo
        .expect("the option is on");
    assert!(a.value.is_none());
}

#[test]
fn body_without_a_default_needs_the_value() {
    let mut d = with_albedo(
        demo(),
        Some(PowerAlbedoSettings {
            enabled: Some(true),
            ..PowerAlbedoSettings::default()
        }),
    );
    d.conditions.orbit.as_mut().unwrap().central = Some(CentralBodyKind::Mars);
    let missing = array(&d).1;
    assert!(
        missing.contains(&"analysis.power.albedo.value".to_owned()),
        "{missing:?}"
    );
    d.analysis
        .power
        .as_mut()
        .unwrap()
        .albedo
        .as_mut()
        .unwrap()
        .value = Some(0.2);
    let missing = array(&d).1;
    assert!(!missing.contains(&"analysis.power.albedo.value".to_owned()));
}
