//! 形態とモードの関節の則の上書き（`[joint.<部品>]`）が、解析ごとにどのモードの則として入力に載るか（#864）。
//! 優先順位そのものは model の `Design::joint_in` のテスト、入力から先の計算は sat-analysis のテストが確かめる。

use fune_model::Design;
use fune_model::design::{JointLaw, JointOverride};
use fune_model::id::Id;
use fune_model::value::Quantity;
use fune_projection::dispatch::project_json_with_configuration;
use fune_projection::{Context, ProjectionError};
use serde_json::Value;
use std::path::Path;

const PADDLE: &str = "SAP_PY";

/// デモ（`SAP_PY` は太陽追尾、範囲は ±90°）。
fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

fn fixed(deg: f64) -> JointOverride {
    JointOverride {
        law: JointLaw::Fixed,
        track: None,
        angle: Some(Quantity::new(deg, "deg")),
    }
}

fn in_mode(mut d: Design, mode: &str, over: JointOverride) -> Design {
    let mode = d.modes.get_mut(mode).unwrap();
    mode.joint.insert(Id::new(PADDLE), over);
    d
}

fn in_configuration(mut d: Design, id: &str, over: JointOverride) -> Design {
    let c = d.configurations.get_mut(id).unwrap();
    c.joint.insert(Id::new(PADDLE), over);
    d
}

/// ケース `case`・形態 `configuration` での、解析 `id` の入力。
fn project(
    d: &Design,
    id: &str,
    case: impl Into<Option<&'static str>>,
    configuration: Option<&str>,
) -> Result<Value, ProjectionError> {
    let resolved = fune_model::resolve(d);
    let ctx = Context::new(d, &resolved, case.into()).unwrap();
    project_json_with_configuration(id, &ctx, configuration).0
}

fn input(d: &Design, id: &str, case: impl Into<Option<&'static str>>) -> Value {
    project(d, id, case, None).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// 入力のどこかにある `SAP_PY` の関節の則（最初に見つかったもの）が `deg` の固定角か。
fn is_fixed_at(law: &Value, deg: f64) -> bool {
    law["fixed"]["angle"]
        .as_f64()
        .or_else(|| law["angle"].as_f64())
        .is_some_and(|a| (a - deg.to_radians()).abs() < 1e-12)
}

/// ケースのモードの則は、そのモードのケースだけで効く（`hot_imaging` は `MISSION`、`cold_safe` は `SAFE`）。
#[test]
fn a_mode_law_applies_in_the_cases_of_that_mode() {
    let d = in_mode(demo(), "SAFE", fixed(30.0));
    let law = |case| input(&d, "power.orbit_generation", case)["array"]["joints"][0]["law"].clone();
    assert!(is_fixed_at(&law("cold_safe"), 30.0), "{}", law("cold_safe"));
    assert_eq!(
        law("hot_imaging"),
        input(&demo(), "power.orbit_generation", "hot_imaging")["array"]["joints"][0]["law"]
    );
}

/// 複数のモードを 1 つの入力で扱う解析は、則が違うモードだけを名前つきで受け取る。上書きの無い設計の入力には欄が出ない。
#[test]
fn analyses_of_several_modes_get_the_law_of_each_mode() {
    let d = in_mode(demo(), "SAFE", fixed(30.0));
    for id in ["power.energy_balance", "power.sizing"] {
        let with = input(&d, id, None);
        let laws = with["mode_joint_laws"].as_object().unwrap();
        assert_eq!(laws.keys().collect::<Vec<_>>(), ["SAFE"], "{id}");
        assert!(is_fixed_at(&laws["SAFE"][PADDLE], 30.0), "{id}: {laws:?}");
        assert!(input(&demo(), id, None).get("mode_joint_laws").is_none());
    }
}

/// 熱の定常は条件ごとに、その条件のモードの則を使う。
#[test]
fn a_steady_thermal_case_uses_the_law_of_its_mode() {
    let d = in_mode(demo(), "SAFE", fixed(30.0));
    let steady = input(&d, "thermal.steady", "hot_imaging");
    let cases = steady["cases"].as_array().unwrap();
    let laws = |mode: &str| {
        let case = cases.iter().find(|c| c["mode_loads"]["mode"]["id"] == mode);
        case.unwrap_or_else(|| panic!("no case of {mode}: {cases:?}"))
            .get("joint_laws")
    };
    assert!(is_fixed_at(&laws("SAFE").unwrap()[PADDLE], 30.0));
    assert!(laws("MISSION").is_none());
}

/// 質量特性: モードの固定の則は見出しの姿勢を回し、走査を無くす。
#[test]
fn mass_properties_follow_the_law_of_the_case_mode() {
    let d = in_mode(demo(), "SAFE", fixed(30.0));
    let of = |d: &Design, case| input(d, "structure.mass_properties", case);
    assert_eq!(of(&d, "hot_imaging"), of(&demo(), "hot_imaging"));
    let turned = of(&d, "cold_safe");
    assert!(turned["joints"].as_array().is_none_or(Vec::is_empty));
    assert_ne!(turned["items"], of(&demo(), "cold_safe")["items"]);
}

/// 形態の則はモードの則に勝つ。形態を選ばなければモードの則に戻る。
#[test]
fn a_configuration_law_wins_over_the_mode_law() {
    let d = in_mode(demo(), "SAFE", fixed(30.0));
    let d = in_configuration(d, "STOWED", fixed(0.0));
    let law = |configuration| {
        let i = project(&d, "power.orbit_generation", "cold_safe", configuration);
        i.unwrap()["array"]["joints"][0]["law"].clone()
    };
    assert!(is_fixed_at(&law(None), 30.0));
    assert!(is_fixed_at(&law(Some("STOWED")), 0.0));
}

/// 打ち上げ向けの解析は、打ち上げの形態の書かれた姿勢のまま計算し、関節を読まない（#857）。則の上書きも、モードと形態のどちらでも結果を変えない。
#[test]
fn launch_analyses_keep_the_written_pose() {
    let mode = in_mode(demo(), "SAFE", fixed(30.0));
    let stowed = in_configuration(demo(), "STOWED", fixed(30.0));
    for id in [
        "structure.launch_fit",
        "structure.static_load",
        "structure.modal_estimate",
        "structure.modal_fem",
    ] {
        let plain = input(&demo(), id, "cold_safe");
        assert_eq!(input(&mode, id, "cold_safe"), plain, "{id}");
        assert_eq!(input(&stowed, id, "cold_safe"), plain, "{id}");
    }
}

/// 上書きの角度が読めなければ、部品ではなく、上書きを書いたファイルの欄を名指しする。
#[test]
fn an_unreadable_override_names_the_place_it_is_written() {
    let bad = JointOverride {
        angle: Some(Quantity::new(30.0, "kg")),
        ..fixed(0.0)
    };
    let paths = |d: &Design, configuration| match project(
        d,
        "power.orbit_generation",
        "cold_safe",
        configuration,
    ) {
        Err(ProjectionError::Missing(m)) => {
            let missing = m.into_vec();
            missing.into_iter().map(|x| x.path).collect::<Vec<_>>()
        }
        other => panic!("{other:?}"),
    };
    let mode = paths(&in_mode(demo(), "SAFE", bad.clone()), None);
    assert_eq!(mode.len(), 1, "{mode:?}");
    assert!(
        mode[0].contains("SAFE") && mode[0].contains(PADDLE),
        "{mode:?}"
    );
    let c = paths(&in_configuration(demo(), "STOWED", bad), Some("STOWED"));
    assert_eq!(c.len(), 1, "{c:?}");
    assert!(c[0].contains("STOWED") && c[0].contains(PADDLE), "{c:?}");
}

/// 地上局を追う則（#862）は、時刻ごとの解析に通信の解析が使う局と一緒に載る。可動範囲だけを見る解析は局を読まない。
#[test]
fn a_station_tracking_law_carries_the_stations_of_the_comm_analysis() {
    let over = JointOverride {
        law: JointLaw::StationTracking,
        track: Some(fune_model::value::Vector3::unitless(1.0, 0.0, 0.0)),
        angle: None,
    };
    let mut d = in_mode(demo(), "MISSION", over);
    let law = &input(&d, "power.orbit_generation", "hot_imaging")["array"]["joints"][0]["law"];
    assert_eq!(law["kind"], "station_tracking");
    let ids = |v: &Value| -> Vec<String> {
        let stations = v.as_array().unwrap().iter();
        stations
            .map(|s| s["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let used = input(&d, "comm.visibility", "hot_imaging");
    assert_eq!(ids(&law["stations"]), ids(&used["stations"]));
    assert!(!ids(&law["stations"]).is_empty());

    d.conditions.ground.clear();
    let without = project(&d, "power.orbit_generation", "hot_imaging", None);
    assert!(without.is_err());
    input(&d, "structure.interference", "hot_imaging");
}

/// ケースがモードを選ぶサイジングは、使わないモードの読めない則では止まらない。使うモード（基本のモード）の則なら止まる。
#[test]
fn sizing_reads_only_the_laws_of_the_modes_it_uses() {
    let bad = || JointOverride {
        angle: Some(Quantity::new(30.0, "kg")),
        ..fixed(0.0)
    };
    let mut d = demo();
    let power = d.analysis.power.as_mut().unwrap();
    power.sequence.clear();
    power.sequences.clear();
    power.active_sequence = None;
    power.base_mode = None;
    let mut d = in_mode(d, "MISSION", bad());
    input(&d, "power.sizing", "cold_safe");
    d.analysis.power.as_mut().unwrap().base_mode = Some("MISSION".into());
    assert!(project(&d, "power.sizing", "cold_safe", None).is_err());
}
