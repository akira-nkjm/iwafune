//! 地球以外の中心天体: デモの機体を月の高度 100 km の極軌道に置き（設計はコードで書き換える。デモのデータは変えない）、
//! 熱（定常・非定常）と β・蝕の季節解析が月の環境の値で動くこと。既定値の無い天体（火星）は環境の値を不足入力にする。

use fune_model::Design;
use fune_model::design::{CentralBodyKind, PropagatorKind};
use fune_model::value::Quantity;
use fune_projection::{Context, aocs, comm, orbit, power, thermal};
use sat_analysis::aocs::unload_time::{MtqFieldGap, MtqFieldReason};
use sat_analysis::aocs::{RwUnloading, UnloadTime};
use sat_analysis::comm::link_budget::LinkDistanceModel;
use sat_analysis::comm::{DataThroughput, LinkBudget};
use sat_analysis::orbit::EclipseSeason;
use sat_analysis::spec::{Analysis, Verdict};
use sat_analysis::thermal::{ThermalSteady, ThermalTransient};
use sat_astro::ephem::CentralBody;
use std::path::Path;

fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

/// 中心天体 `body` の高度 100 km の極軌道（太陽同期・LTDN は外す）。熱の環境条件の値は書かず、プリセットだけにする。
fn about(body: CentralBodyKind) -> Design {
    let mut d = demo();
    let o = d.conditions.orbit.as_mut().expect("orbit");
    o.central = Some(body);
    o.altitude = Some(Quantity::new(100.0, "km"));
    o.sun_synchronous = None;
    o.ltdn = None;
    o.inclination = Some(Quantity::new(90.0, "deg"));
    o.raan = Some(Quantity::new(0.0, "deg"));
    o.duration = Some(Quantity::new(30.0, "d"));
    let t = d.analysis.thermal.as_mut().expect("thermal settings");
    for c in t.cases.values_mut() {
        c.solar_flux = None;
        c.albedo = None;
        c.planet_ir = None;
    }
    d
}

/// パスの探索をケースの元期・β で変えても、月周回の成立判定は回線バジェットと同じ期間と距離で行う。
#[test]
fn lunar_throughput_uses_the_link_budget_range_and_margin() {
    let mut design = about(CentralBodyKind::Moon);
    design.conditions.orbit.as_mut().unwrap().propagator = Some(PropagatorKind::Kepler);
    design
        .requirements
        .get_mut("R_MISSION")
        .unwrap()
        .constraint
        .value = Some(Quantity::new(2.0, "d"));
    design.cases.get_mut("hot_imaging").unwrap().epoch = Some("2027-04-02T00:00:00Z".to_owned());
    design.analysis.comm.as_mut().unwrap().data_downlink = Some("s_down".to_owned());

    for (min_elevation, model) in [
        (10.0, LinkDistanceModel::StationToBody),
        (90.0, LinkDistanceModel::EarthToBody),
    ] {
        let station = design.analysis.comm.as_ref().unwrap().stations[0].clone();
        design
            .conditions
            .ground
            .get_mut(&station)
            .unwrap()
            .min_elevation = Some(Quantity::new(min_elevation, "deg"));
        let resolved = fune_model::resolve(&design);
        let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
        let budget = LinkBudget::run(&comm::link_budget(&ctx).unwrap()).unwrap();
        let input = comm::data_throughput(&ctx).unwrap();
        assert_ne!(
            input.sampling.orbit.epoch(),
            input.range_orbit.as_ref().unwrap().epoch()
        );
        let throughput = DataThroughput::run(&input).unwrap();
        let closure = &throughput.station_closures[0];
        let link = budget
            .links
            .iter()
            .find(|l| {
                Some(l.name.as_str()) == input.downlink.as_deref() && l.station == closure.station
            })
            .unwrap();
        assert_eq!(link.distance_model, model);
        assert_eq!(closure.range.slant_range, Some(link.slant_range));
        assert_eq!(closure.range.margin_db, Some(link.margin_db));
    }
}

/// 月周回: 熱の定常・非定常が月のアルベド 0.12 と地方時で変わる赤外（夜側 ≈ 5.4 W/m²）で動き、高温のケースは
/// 低温のケースより平均でも最高でも暖かい。季節解析の最長の蝕は高度 100 km の月の影（β = 0 で ≈ 46 分）以下。
#[test]
fn lunar_orbit_thermal_and_eclipse_use_lunar_environment() {
    let mut design = about(CentralBodyKind::Moon);
    // 環境の値と「高温は低温より暖かい」を見るテストなので、外面の影（#424）は切る。影を数えると、高温のケース（ナディア指向・β 60°）は
    // +Y 面のセル SP_PY の直達日射が展開パドルの影で半分ほどに減り（下の `lunar_shadowing_…` が測る）、平均温度が低温のケース（太陽指向）より低くなる
    design.analysis.thermal.as_mut().unwrap().shadowing = Some(false);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let steady = thermal::steady(&ctx).unwrap();
    let out = ThermalSteady::run(&steady).unwrap();
    let case = |id: &str| out.cases.iter().find(|c| c.id == id).unwrap();
    let (hot, cold) = (case("hot"), case("cold"));
    for c in [hot, cold] {
        assert_eq!(c.environment.albedo.value(), 0.12);
        assert!(c.environment.planet_ir.is_none());
        assert!((c.environment.night_ir.unwrap().value() - 5.387).abs() < 1e-2);
    }
    assert_eq!(hot.environment.solar_flux.unwrap().value(), 1414.0);
    // 高温（β 60°・発熱の多いモード）は低温（β 0・セーフモード）より最高の温度が高い
    let max = |c: &sat_analysis::thermal::steady::ThermalSteadyCaseResult| {
        c.nodes
            .iter()
            .filter(|n| n.node != "BAT" && n.node != "CAM")
            .map(|n| n.temperature.value())
            .fold(0.0, f64::max)
    };
    // #472: 電池とカメラはヒータが設定温度の近くに保つので（どちらのケースでも 15〜16 °C 付近）、最高の温度はヒータの節点を除いて見る。
    // また、セルの吸収を電気出力を引いた正味（α 0.6）で数えるようになり、ナディア指向の高温のケースの平均は、太陽指向でセルが日を受ける低温のケースの平均より
    // 低くなった（ヒータの節点を除いて 266.0 K と 269.1 K）ので、順序は平均ではなく最高の温度で見る
    assert!(max(hot) > max(cold));
    let transient = thermal::transient(&ctx).unwrap();
    assert_eq!(transient.timeline.orbit().central(), CentralBody::Moon);
    let t = ThermalTransient::run(&transient).unwrap();
    assert!(t.environment.night_ir.is_some());

    let season = orbit::eclipse_season(&ctx).unwrap();
    assert_eq!(season.orbit.central, CentralBody::Moon);
    let s = EclipseSeason::run(&season).unwrap();
    let longest = s.max_eclipse_duration.value();
    assert!(longest > 0.0 && longest < 47.0 * 60.0, "{longest}");
}

/// 既定値の無い天体（火星）: 熱の環境条件のアルベド・赤外と、プリセットの 1 AU の太陽光の代わりの太陽光の強さを不足入力にする。
/// 電源の逆算の太陽距離は不足にしない（書かなければ、ミッション期間の中の最大の太陽距離を解析が使う）。
#[test]
fn mars_orbit_requires_environment_values() {
    let design = about(CentralBodyKind::Mars);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let missing: Vec<String> = thermal::steady(&ctx)
        .unwrap_err()
        .into_vec()
        .iter()
        .filter_map(|m| m.target.as_ref().map(ToString::to_string))
        .collect();
    for key in ["albedo", "planet_ir", "solar_flux"] {
        let path = format!("analysis.thermal.case.hot.{key}");
        assert!(missing.contains(&path), "{path}: {missing:?}");
    }
    let sizing: Vec<String> = match power::sizing(&ctx) {
        Ok(_) => Vec::new(),
        Err(m) => m
            .into_vec()
            .iter()
            .filter_map(|m| m.target.as_ref().map(ToString::to_string))
            .collect(),
    };
    assert!(
        !sizing.contains(&"analysis.power.sizing.sun_distance".to_owned()),
        "{sizing:?}"
    );
}

/// 地球以外の中心天体で `sun_synchronous = true` を使うと、その欄を不足入力として名指しする。
/// 地球は従来どおり太陽同期の傾斜角と LTDN からの RAAN が入る。
#[test]
fn non_earth_sun_synchronous_is_reported_as_missing() {
    let paths = |body: CentralBodyKind| -> Vec<String> {
        let mut d = about(body);
        let o = d.conditions.orbit.as_mut().expect("orbit");
        o.sun_synchronous = Some(true);
        o.inclination = None;
        o.raan = None;
        o.ltdn = (body == CentralBodyKind::Earth).then(|| "10:30".into());
        let resolved = fune_model::resolve(&d);
        let ctx = Context::new(&d, &resolved, Some("hot_imaging")).unwrap();
        let mut m = fune_projection::MissingInputs::new();
        let spec = ctx.orbit(&mut m);
        assert_eq!(spec.is_some(), m.is_empty());
        m.into_vec().iter().map(|x| x.path.clone()).collect()
    };
    for body in [CentralBodyKind::Moon, CentralBodyKind::Mars] {
        let missing = paths(body);
        assert_eq!(missing, ["conditions.orbit.sun_synchronous"], "{body:?}");
    }
    assert!(paths(CentralBodyKind::Earth).is_empty());
}

/// 月周回では LTDN が RAAN の既定値にも明示した値にも影響しない。
#[test]
fn lunar_ltdn_leaves_the_default_or_written_raan() {
    for raan in [None, Some(1.0)] {
        let mut design = about(CentralBodyKind::Moon);
        let orbit = design.conditions.orbit.as_mut().unwrap();
        orbit.ltdn = Some("10:30".into());
        orbit.raan = raan.map(|value| Quantity::new(value, "rad"));

        let resolved = fune_model::resolve(&design);
        let ctx = Context::new(&design, &resolved, None).unwrap();
        let mut missing = fune_projection::MissingInputs::new();
        let spec = ctx.orbit(&mut missing).expect("lunar orbit");
        assert!(missing.is_empty());
        assert_eq!(spec.elements.raan.value(), raan.unwrap_or(0.0));
    }
}

/// 月・火星のまわりで RW アンロード頻度を解くと、空力・磁気トルクが 0 になる理由が判定に出る
/// （月は大気・磁場が無いので `Ok`、火星は大気のモデルが無いので `Warning`）。地球のデモでは判定を足さない。
#[test]
fn rw_unloading_about_other_bodies_states_the_environment_models() {
    let run = |body: CentralBodyKind| {
        let design = about(body);
        let resolved = fune_model::resolve(&design);
        let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
        let input = aocs::rw_unloading(&ctx).unwrap();
        RwUnloading::run(&input).unwrap()
    };
    let note = |o: &sat_analysis::aocs::RwUnloadingOutput| {
        o.checks
            .iter()
            .find(|c| c.key == "environment_models")
            .cloned()
    };
    let moon = note(&run(CentralBodyKind::Moon)).expect("note for the Moon");
    assert_eq!(moon.verdict, Verdict::Ok);
    assert!(
        moon.message
            .contains("Aerodynamic torque is 0 for this body"),
        "{}",
        moon.message
    );
    let mars = note(&run(CentralBodyKind::Mars)).expect("note for Mars");
    assert_eq!(mars.verdict, Verdict::Warning);
    assert!(
        mars.message
            .contains("this body has atmosphere but there is no model for it"),
        "{}",
        mars.message
    );
    assert!(note(&run(CentralBodyKind::Earth)).is_none());
}

/// 地球以外で磁場を軌道から求める MTQ のアンロード時間は、磁場が 0 の「トルクが 0」とせず、解析を失敗させずに
/// MTQ の結果を外して理由（`mtq_field_gap`）を返す（月は磁場が無い）。
#[test]
fn unload_time_about_other_bodies_leaves_out_the_mtq_with_a_reason() {
    let run = |body| {
        let design = about(body);
        let resolved = fune_model::resolve(&design);
        let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
        let input = aocs::unload_time(&ctx).unwrap();
        UnloadTime::run(&input).unwrap()
    };
    let moon = run(CentralBodyKind::Moon);
    assert!(moon.mtq.is_none());
    // デモにスラスタは無いので、RCS で足りない
    assert_eq!(
        moon.mtq_field_gap,
        Some(MtqFieldGap {
            reason: MtqFieldReason::Absent,
            covered_by_rcs: false,
        })
    );
    let earth = run(CentralBodyKind::Earth);
    assert!(earth.mtq.is_some() && earth.mtq_field_gap.is_none());
}

/// 太陽が中心天体の軌道は、β と蝕の季節解析が（`beta_angle_rad` の前に）エラーで断る。
#[test]
fn eclipse_season_about_the_sun_is_an_error() {
    let design = about(CentralBodyKind::Sun);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let input = orbit::eclipse_season(&ctx).unwrap();
    let err = EclipseSeason::run(&input).unwrap_err().to_string();
    assert!(err.contains("An orbit around the Sun"), "{err}");
}

/// 月周回の外面の影（#424）。低温のケースは太陽指向（+X が太陽）なので、太陽は常に +X 側の面だけを照らし、遮る箱が無く、影が直達日射を減らすことはない。
/// ただし覆われた面積（センサーの下のセルの面、−Z パネルを貫くスラスタなど。#446）は、影を切らない限りアルベドと惑星の赤外を受けないので、
/// 影ありの入熱の合計は影なしより少し少なく、減りは「覆われた割合の最大の面」の割合を超えない（各面の入熱は覆われた割合の分だけ減るので、合計の減りは
/// 面ごとの入熱 × 覆われた割合の和で、これは合計 × 最大の割合以下）。
/// 高温のケースはナディア指向で太陽が機体のいろいろな向きから来るので、+Y 面のセル SP_PY が展開パドル（+X の縁から +Y へ立つ）の影に入り、
/// 影なしより入熱の合計が減る。この減りが、影を数えた平均温度が低温のケースを下回る原因（影なしでは高温が暖かい）。
#[test]
fn lunar_shadowing_removes_hot_case_input_but_not_the_sun_pointing_cold_case() {
    let heat = |shadowing: Option<bool>| {
        let mut design = about(CentralBodyKind::Moon);
        design.analysis.thermal.as_mut().unwrap().shadowing = shadowing;
        let resolved = fune_model::resolve(&design);
        let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
        ThermalSteady::run(&thermal::steady(&ctx).unwrap()).unwrap()
    };
    let (on, off) = (heat(None), heat(Some(false)));
    let total = |o: &sat_analysis::thermal::steady::ThermalSteadyOutput, id: &str| -> f64 {
        let c = o.cases.iter().find(|c| c.id == id).unwrap();
        c.nodes.iter().map(|n| n.absorbed.value()).sum()
    };
    let cold = on.cases.iter().find(|c| c.id == "cold").unwrap();
    let covered_max = cold
        .shadowing
        .as_ref()
        .unwrap()
        .parts
        .iter()
        .map(|p| p.covered.map_or(0.0, |f| f.value()))
        .fold(0.0, f64::max);
    let drop = total(&off, "cold") - total(&on, "cold");
    assert!(
        drop > 0.0 && drop <= covered_max * total(&off, "cold"),
        "{drop} {covered_max}"
    );
    assert!(total(&on, "hot") < total(&off, "hot") - 1.0);
    let hot = on.cases.iter().find(|c| c.id == "hot").unwrap();
    let sp_py = hot
        .shadowing
        .as_ref()
        .unwrap()
        .parts
        .iter()
        .find(|p| p.id == "SP_PY")
        .unwrap();
    assert!(sp_py.mean.value() < 0.5, "{}", sp_py.mean.value());
}

/// 高度低下は地球の軌道だけ。月・火星・太陽の軌道では、解析の入力の誤りにせず、中心天体を対象にした「対象外」の不足入力で返す
/// （ほかの不足を混ぜず、理由に地球の軌道だけだと書く）。地球の軌道は従来どおり入力を作る。
#[test]
fn decay_around_another_body_is_not_applicable() {
    for body in [
        CentralBodyKind::Moon,
        CentralBodyKind::Mars,
        CentralBodyKind::Sun,
    ] {
        let d = about(body);
        let resolved = fune_model::resolve(&d);
        let ctx = Context::new(&d, &resolved, None).unwrap();
        let got: Vec<(String, String)> = orbit::decay(&ctx)
            .unwrap_err()
            .into_vec()
            .into_iter()
            .map(|m| (m.path, m.reason))
            .collect();
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].0, "conditions.orbit.central");
        assert!(
            got[0].1.starts_with("Not applicable") && got[0].1.contains("Earth only"),
            "{got:?}"
        );
    }
    let d = about(CentralBodyKind::Earth);
    let resolved = fune_model::resolve(&d);
    let ctx = Context::new(&d, &resolved, None).unwrap();
    assert!(orbit::decay(&ctx).is_ok());
}
