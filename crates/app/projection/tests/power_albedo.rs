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
    let o = d.conditions.orbit.as_mut().unwrap();
    o.central = Some(CentralBodyKind::Mars);
    o.sun_synchronous = None;
    o.ltdn = None;
    o.inclination = Some(fune_model::value::Quantity::new(90.0, "deg"));
    o.raan = Some(fune_model::value::Quantity::new(0.0, "deg"));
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

/// ラグランジュ点の軌道の中心天体は `primary`/`secondary` から決まる（残った `central` は使われない）。
#[test]
fn libration_orbit_uses_the_real_central_body() {
    use fune_model::design::{LibrationPointKind, OrbitSettings, OrbitSource};
    let libration = |secondary, central| {
        let mut d = with_albedo(
            demo(),
            Some(PowerAlbedoSettings {
                enabled: Some(true),
                ..PowerAlbedoSettings::default()
            }),
        );
        d.conditions.orbit = Some(OrbitSettings {
            source: Some(OrbitSource::Libration),
            epoch: Some("2030-01-01T00:00:00Z".to_owned()),
            primary: Some(CentralBodyKind::Sun),
            secondary: Some(secondary),
            point: Some(LibrationPointKind::L2),
            central,
            ..OrbitSettings::default()
        });
        d.phases.clear();
        array(&d).1
    };
    let key = "analysis.power.albedo.value".to_owned();
    // 残った central = mars は使われず、実際の天体（地球）には既定値がある
    assert!(!libration(CentralBodyKind::Earth, Some(CentralBodyKind::Mars)).contains(&key));
    // 逆に central = earth が残っていても、実際の天体（火星）に既定値が無ければ不足入力
    assert!(libration(CentralBodyKind::Mars, Some(CentralBodyKind::Earth)).contains(&key));
}
