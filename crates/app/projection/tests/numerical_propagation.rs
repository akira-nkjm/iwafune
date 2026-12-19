//! 要素の軌道の `propagator = "numerical"`（#549 の段 2）: 時系列の解析は平均要素から数値伝播する軌道を使い、要素を読む解析は
//! 解析的なまま。換算できない軌道は J2 に戻り、理由を記録する。書かなければ今までと同じ入力。

use fune_model::design::PropagatorKind;
use fune_model::{Design, Resolved};
use fune_projection::{Context, PropagationLog, PropagationReport, project_json};
use sat_astro::orbit::{OrbitSpec, Propagator, Trajectory};
use serde_json::Value;
use std::path::Path;

fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

fn numerical_demo() -> Design {
    let mut design = demo();
    design.conditions.orbit.as_mut().expect("orbit").propagator = Some(PropagatorKind::Numerical);
    design
}

/// 解析 `id` の入力と、射影が記録した伝播の扱い。
fn project(design: &Design, id: &str) -> (Value, Option<PropagationReport>) {
    let resolved: Resolved = fune_model::resolve(design);
    let log = PropagationLog::new();
    let ctx = Context::new(design, &resolved, Some("eclipse_worst"))
        .expect("case")
        .with_propagation(Some(&log));
    let input = project_json(id, &ctx).expect("input");
    (input, log.report())
}

/// 入力の中の最初の軌道の `propagator.method`（`elements` を持つオブジェクトを探す）。
fn method(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            if map.contains_key("elements") {
                return map
                    .get("propagator")?
                    .get("method")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
            }
            map.values().find_map(method)
        }
        Value::Array(items) => items.iter().find_map(method),
        _ => None,
    }
}

/// 時系列の解析（電源・熱・可視・姿勢の時系列）は数値伝播の軌道を使い、力は J2 の重力と太陽・月に、設計の機体の値の抗力・太陽輻射圧。
#[test]
fn time_series_analyses_use_the_numerical_trajectory() {
    let design = numerical_demo();
    for id in [
        "power.orbit_generation",
        "power.energy_balance",
        "thermal.transient",
        "comm.visibility",
        "aocs.sensor_fov",
    ] {
        let (input, report) = project(&design, id);
        assert_eq!(method(&input).as_deref(), Some("numerical_mean"), "{id}");
        let Some(PropagationReport::Numerical { forces, .. }) = report else {
            panic!("{id}: {report:?}");
        };
        // 値のそろったデモは、設計の機体の値で抗力と太陽輻射圧が入る（値は `numerical_forces` が確かめる）
        assert_eq!(
            forces.describe(),
            "J2 gravity, third bodies Sun and Moon, atmospheric drag, solar radiation pressure"
        );
    }
}

/// 長い期間・要素そのものを読む解析は解析的なまま（J2）で、そのことを記録する。
#[test]
fn element_and_long_span_analyses_stay_analytic() {
    let design = numerical_demo();
    for id in ["orbit.eclipse_season", "orbit.decay"] {
        let (input, report) = project(&design, id);
        assert_eq!(method(&input).as_deref(), Some("j2"), "{id}");
        assert_eq!(report, Some(PropagationReport::Analytic), "{id}");
    }
}

/// 書かなければ（`j2`）今までと同じ入力で、何も記録しない。numerical でも要素（長半径・RAAN など）は同じ値で渡る。
#[test]
fn without_the_setting_the_input_is_unchanged() {
    let plain = demo();
    for id in ["power.orbit_generation", "orbit.eclipse_season"] {
        let (input, report) = project(&plain, id);
        assert_eq!(method(&input).as_deref(), Some("j2"), "{id}");
        assert_eq!(report, None, "{id}");
        let (numerical, _) = project(&numerical_demo(), id);
        let strip = |mut v: Value| {
            fn drop_method(v: &mut Value) {
                match v {
                    Value::Object(map) => {
                        if map.contains_key("elements") {
                            map.remove("propagator");
                        }
                        map.values_mut().for_each(drop_method);
                    }
                    Value::Array(a) => a.iter_mut().for_each(drop_method),
                    _ => {}
                }
            }
            drop_method(&mut v);
            v
        };
        assert_eq!(strip(input), strip(numerical), "{id}");
    }
}

fn series_orbit(design: &Design) -> (Option<Trajectory>, Option<PropagationReport>) {
    let resolved: Resolved = fune_model::resolve(design);
    let log = PropagationLog::new();
    let ctx = Context::bare(design, &resolved).with_propagation(Some(&log));
    let orbit = ctx.case_trajectory(&mut fune_projection::MissingInputs::new());
    (orbit, log.report())
}

/// 数値の軌道の位置は、J2 の解析解から短周期項の数倍までしかずれず、1 日を通して外れない（J2 (Re/a)² a ≈ 6.3 km の 5 倍を上限にする。
/// 上限の根拠は sat-astro の同名の検証）。ずれは 0 でもない（同じ軌道を使っていないことの確認）。
#[test]
fn the_sampled_positions_differ_from_j2_by_short_period_terms_only() {
    let (j2, none) = series_orbit(&demo());
    assert_eq!(none, None);
    let (numerical, report) = series_orbit(&numerical_demo());
    assert!(matches!(report, Some(PropagationReport::Numerical { .. })));
    let (Some(j2), Some(numerical)) = (j2, numerical) else {
        panic!("orbits");
    };
    assert!(matches!(
        numerical.elements().map(|o| &o.propagator),
        Some(Propagator::NumericalMean { .. })
    ));
    // 周期・高度は書かれた平均要素のまま
    assert_eq!(numerical.cycle(), j2.cycle());
    assert_eq!(numerical.altitude_m(), j2.altitude_m());
    let times: Vec<f64> = (0..=288).map(|k| f64::from(k) * 300.0).collect();
    let (a, b) = (
        j2.states_at(&times).expect("j2"),
        numerical.states_at(&times).expect("numerical"),
    );
    let worst = a
        .iter()
        .zip(&b)
        .map(|(x, y)| (x.r_eci - y.r_eci).norm())
        .fold(0.0, f64::max);
    let elements: &OrbitSpec = j2.elements().expect("elements");
    let a_m = elements.elements.semi_major_axis.value();
    let amplitude = sat_astro::ephem::CentralBody::Earth.j2()
        * (sat_astro::ephem::CentralBody::Earth.radius_m() / a_m).powi(2)
        * a_m;
    assert!(
        worst > 0.1 * amplitude && worst < 5.0 * amplitude,
        "{worst}"
    );
}

/// 臨界傾斜角の軌道は換算できないので J2 のまま。理由を記録し、解析は失敗しない。
#[test]
fn a_critical_inclination_falls_back_to_j2_with_the_reason() {
    let mut design = numerical_demo();
    {
        let orbit = design.conditions.orbit.as_mut().expect("orbit");
        orbit.sun_synchronous = None;
        orbit.inclination = Some(fune_model::value::Quantity::new(63.4349, "deg"));
    }
    let (input, report) = project(&design, "power.orbit_generation");
    assert_eq!(method(&input).as_deref(), Some("j2"));
    let Some(PropagationReport::FellBack { reasons }) = report else {
        panic!("{report:?}");
    };
    assert!(
        reasons.iter().any(|r| r.contains("critical inclination")),
        "{reasons:?}"
    );
}

fn not_applied(design: &Design) -> Vec<String> {
    let resolved: Resolved = fune_model::resolve(design);
    let mut all = fune_model::check(design);
    all.extend(fune_projection::propagation_check::check(design, &resolved));
    all.into_iter()
        .filter(|d| d.code == "setting.not_applied")
        .map(|d| d.message)
        .collect()
}

/// `fune check`: 数値伝播になる軌道は何も言わず、戻る軌道だけが理由つきの警告。
#[test]
fn check_warns_only_when_the_orbit_falls_back() {
    assert!(not_applied(&numerical_demo()).is_empty());
    let mut design = numerical_demo();
    {
        let orbit = design.conditions.orbit.as_mut().expect("orbit");
        orbit.sun_synchronous = None;
        orbit.inclination = Some(fune_model::value::Quantity::new(63.4349, "deg"));
    }
    let messages = not_applied(&design);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("critical inclination"),
        "{}",
        messages[0]
    );
}
