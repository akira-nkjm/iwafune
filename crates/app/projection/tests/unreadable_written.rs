//! 書かれているのに読めない値（次元違い・単位が読めない・形が違う）は、無いことにも空の表にもせず、対象を名指しした不足入力になる。
//! 検査（`fune check`）が誤りにする値は、編集では書けず、ファイルを直接書いたときだけ解析に届く（#697）。

use fune_model::Design;
use fune_model::design::AocsSettings;
use fune_model::value::{Authored, Curve, Quantity, RangeValue, Scalar, Value, Vector3};
use fune_projection::parts::written;
use fune_projection::{Context, ProjectionError, project_json};
use fune_store::FileSet;
use fune_store::read::design_of;
use std::path::Path;

fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

/// 解析 `id` を射影して、不足入力のパスを返す（組み立てられれば空）。
fn missing_paths(design: &Design, id: &str) -> Vec<String> {
    let resolved = fune_model::resolve(design);
    let ctx = Context::new(design, &resolved, Some("hot_imaging")).unwrap();
    match project_json(id, &ctx) {
        Ok(_) => Vec::new(),
        Err(ProjectionError::Missing(m)) => m.into_vec().into_iter().map(|x| x.path).collect(),
        Err(e) => panic!("{id}: {e}"),
    }
}

fn set_value(d: &mut Design, part: &str, attr: &str, value: Value) {
    d.parts
        .get_mut(part)
        .expect("part")
        .attr
        .insert(fune_model::Id::new(attr), Authored::bare(value));
}

fn scalar(value: f64, unit: &str) -> Value {
    Value::Scalar(Scalar::new(value, unit))
}

fn aocs_mut(d: &mut Design) -> &mut AocsSettings {
    d.analysis.aocs.get_or_insert_with(Default::default)
}

/// ベクトル設定（圧力中心・残留磁気）の単位の次元が違えば、書いた欄を名指しする（長さ・磁気モーメントのまま通さない）。
#[test]
fn a_vector_setting_with_the_wrong_dimension_is_a_missing_input() {
    let bad = |unit: &str| Vector3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
        unit: Some(unit.to_owned()),
        frame: None,
    };
    for (field, path) in [
        ("cp_offset_aero", "analysis.aocs.cp_offset_aero"),
        ("cp_offset_srp", "analysis.aocs.cp_offset_srp"),
        ("residual_dipole", "analysis.aocs.residual_dipole"),
    ] {
        let mut d = demo();
        let s = aocs_mut(&mut d);
        match field {
            "cp_offset_aero" => s.cp_offset_aero = Some(bad("kg")),
            "cp_offset_srp" => s.cp_offset_srp = Some(bad("kg")),
            _ => s.residual_dipole = Some(bad("kg")),
        }
        let missing = missing_paths(&d, "aocs.rw_unloading");
        assert!(missing.iter().any(|p| p == path), "{path}: {missing:?}");
    }
}

/// 損失の設定に、無次元でない単位（長さ）を書けば、dB に直さず不足入力にする。
#[test]
fn a_loss_in_a_length_unit_is_a_missing_input() {
    let mut d = demo();
    let link = d
        .analysis
        .comm
        .as_mut()
        .unwrap()
        .links
        .get_mut("s_down")
        .unwrap();
    link.pointing_loss = Some(Quantity::new(3.0, "m"));
    let missing = missing_paths(&d, "comm.link_budget");
    assert!(
        missing
            .iter()
            .any(|p| p == "analysis.comm.link.s_down.pointing_loss"),
        "{missing:?}"
    );
}

/// 単位つきの荷重倍数は加速度の次元でなければならない（質量の単位を `g` に直さない）。
#[test]
fn a_load_factor_in_a_mass_unit_is_a_missing_input() {
    let mut d = demo();
    d.conditions.launch.as_mut().unwrap().load_axial = Some(Quantity::new(6.0, "kg"));
    let missing = missing_paths(&d, "structure.static_load");
    assert!(
        missing.iter().any(|p| p == "conditions.launch.load_axial"),
        "{missing:?}"
    );
}

/// 曲線の引数と値の数が違えば、長い方を黙って切り捨てず、表の欄を指す不足入力にする。
#[test]
fn a_curve_with_different_lengths_is_a_missing_input() {
    let mut d = demo();
    d.conditions.orbit.as_mut().unwrap().dose_rate_by_shielding = Some(Curve {
        at: vec![1.0, 10.0, 20.0],
        at_unit: "mm".into(),
        values: vec![100.0, 10.0],
        unit: "Gy/yr".into(),
    });
    set_value(&mut d, "OBC", "tid_tolerance", scalar(100.0, "Gy"));
    let missing = missing_paths(&d, "orbit.total_dose");
    assert!(
        missing
            .iter()
            .any(|p| p == "conditions.orbit.dose_rate_by_shielding"),
        "{missing:?}"
    );
}

/// 許容線量が読めない（範囲・単位が読めない）なら、未指定にせず部品の欄を名指しする。
#[test]
fn an_unreadable_dose_tolerance_is_a_missing_input() {
    for bad in [
        Value::Range(RangeValue {
            min: 100.0,
            max: 200.0,
            unit: "Gy".into(),
        }),
        scalar(100.0, "furlongs"),
    ] {
        let mut d = demo();
        d.conditions.orbit.as_mut().unwrap().dose_rate_by_shielding = Some(Curve {
            at: vec![1.0, 10.0],
            at_unit: "mm".into(),
            values: vec![100.0, 10.0],
            unit: "Gy/yr".into(),
        });
        set_value(&mut d, "OBC", "tid_tolerance", bad.clone());
        let missing = missing_paths(&d, "orbit.total_dose");
        assert!(
            missing.iter().any(|p| p == "OBC.tid_tolerance"),
            "{bad:?}: {missing:?}"
        );
    }
}

/// データレートがスカラーでも状態ごとの値でもない（ベクトル）なら、空の表にせず部品の欄を名指しする。
#[test]
fn a_data_rate_that_is_not_a_scalar_is_a_missing_input() {
    let mut d = demo();
    let v = Vector3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
        unit: None,
        frame: None,
    };
    set_value(&mut d, "OBC", "hk_rate", Value::Vec3(v));
    let missing = missing_paths(&d, "cdh.data_budget");
    assert!(missing.iter().any(|p| p == "OBC.hk_rate"), "{missing:?}");
}

/// データレートの単位が読めなければ（SI の値が無く、書いた値だけが残る）、そのレートの部品を外さず、部品の欄を名指しする。
/// 別にデータを発生する部品が残っていても、この部品のレートを除いた入力にはしない。
#[test]
fn a_data_rate_with_an_unknown_unit_is_a_missing_input() {
    let mut d = demo();
    set_value(&mut d, "OBC", "hk_rate", scalar(2.0, "no_such_unit"));
    let missing = missing_paths(&d, "cdh.data_budget");
    assert!(missing.iter().any(|p| p == "OBC.hk_rate"), "{missing:?}");
}

/// 消費電力が読めない（単位が読めない・次元が違う・状態ごとの値の 1 つが読めない・形が違う）部品は、合計から黙って外さず、
/// 電力を使うどの解析でも部品の欄を名指しする。
#[test]
fn an_unreadable_power_is_a_missing_input_in_every_analysis_that_uses_it() {
    let by_state = |unit: &str| {
        let cell = |v: f64, unit: &str| Authored::bare(Scalar::new(v, unit));
        Value::ByState(
            [
                ("off".into(), cell(0.0, "W")),
                ("on".into(), cell(5.0, unit)),
            ]
            .into(),
        )
    };
    let range = Value::Range(RangeValue {
        min: 1.0,
        max: 2.0,
        unit: "W".into(),
    });
    for bad in [
        scalar(5.0, "furlong"),
        scalar(5.0, "kg"),
        by_state("furlong"),
        by_state("kg"),
        range,
    ] {
        let mut d = demo();
        set_value(&mut d, "OBC", "power", bad.clone());
        for id in [
            "power.mode_load",
            "power.energy_balance",
            "power.sizing",
            "thermal.steady",
            "thermal.transient",
        ] {
            let missing = missing_paths(&d, id);
            assert_eq!(missing, ["OBC.power"], "{id}: {bad:?}");
        }
    }
}

/// 熱の RF 出力と発熱の割合も、読めなければ「書かれていない」（RF 0 W・全部が熱）にせず、部品の欄を名指しする。
/// 発熱の割合が読めれば RF 出力は使わないので、RF 出力が読めなくても不足にしない。
#[test]
fn an_unreadable_heat_split_is_a_missing_input() {
    let mut d = demo();
    set_value(&mut d, "STX", "rf_output", scalar(2.0, "furlong"));
    assert_eq!(missing_paths(&d, "thermal.steady"), ["STX.rf_output"]);
    set_value(&mut d, "STX", "heat_fraction", scalar(0.5, ""));
    assert!(missing_paths(&d, "thermal.steady").is_empty());
    // 割合が書かれていて読めないときも、使わない RF 出力は不足にしない
    set_value(&mut d, "STX", "heat_fraction", scalar(0.5, "kg"));
    assert_eq!(missing_paths(&d, "thermal.steady"), ["STX.heat_fraction"]);

    let mut d = demo();
    set_value(&mut d, "OBC", "heat_fraction", scalar(0.5, "W"));
    assert_eq!(missing_paths(&d, "thermal.steady"), ["OBC.heat_fraction"]);
}

/// サーモスタット付きのヒータは `on` の電力だけを使うが、ほかの状態が読めないときも部品の欄を 1 件で名指しする。
#[test]
fn an_unreadable_heater_state_is_a_missing_input() {
    let power = |on: &str, off: &str| {
        let cell = |value: f64, unit: &str| Authored::bare(Scalar::new(value, unit));
        Value::ByState([("on".into(), cell(3.0, on)), ("off".into(), cell(0.0, off))].into())
    };
    for (on, off, missing) in [
        ("W", "W", &[][..]),
        ("W", "furlong", &["HTR_BAT.power"]),
        ("kg", "W", &["HTR_BAT.power"]),
        ("kg", "furlong", &["HTR_BAT.power"]),
    ] {
        let mut d = demo();
        set_value(&mut d, "HTR_BAT", "power", power(on, off));
        for id in ["thermal.steady", "thermal.transient"] {
            assert_eq!(missing_paths(&d, id), missing, "{id}: {on} {off}");
        }
    }
}

/// センサの視野と禁止角が読めなければ、禁止角の無いセンサにせず、部品の欄を名指しする。
#[test]
fn an_unreadable_sensor_angle_is_a_missing_input() {
    for attr in [
        "fov_half_angle",
        "exclusion_sun",
        "exclusion_earth",
        "exclusion_moon",
    ] {
        for unit in ["furlong", "kg"] {
            let mut d = demo();
            let sensor = sensor_of(&d);
            set_value(&mut d, &sensor, attr, scalar(20.0, unit));
            let missing = missing_paths(&d, "aocs.sensor_fov");
            assert_eq!(missing, [format!("{sensor}.{attr}")], "{unit}");
        }
    }
}

/// 視線を持つスタートラッカの部品 ID。
fn sensor_of(d: &Design) -> String {
    let resolved = fune_model::resolve(d);
    let tracker = |p: &&fune_model::resolve::ResolvedPart| {
        p.role == Some(fune_model::builtin::Role::StarTracker) && p.value("boresight").is_some()
    };
    let part = resolved.parts.values().find(tracker);
    part.expect("the demo has a star tracker").id.clone()
}

const FUNE: &str = "[project]\nname = \"t\"\n[[catalog]]\nname = \"local\"\npath = \"catalog\"\n";
const MATERIAL: &str = "[material.al]\ndensity = { value = 2700.0, unit = \"kg/m^3\" }\nyoungs_modulus = { value = 70.0, unit = \"GPa\" }\npoisson_ratio = 0.3\n[material.beam]\nyoungs_modulus = { value = 70.0, unit = \"GPa\" }\npoisson_ratio = 0.3\n";
const PLATE: &str = "kind = \"panel\"\n[attr]\nsize = { x = 0.2, y = 0.3, z = 0.002, unit = \"m\" }\nthickness = { value = 0.002, unit = \"m\" }\nmaterial = \"al\"\n";
const CLAMP_X: &str = "launch_constraint = \"base_fixed\"\nlaunch_constraint_face = \"-x\"\n";

fn structure(files: &[(&str, &str)]) -> Design {
    let mut set = FileSet::new();
    set.insert("fune.toml", FUNE);
    set.insert("analysis/structure.toml", MATERIAL);
    for (path, text) in files {
        set.insert(*path, *text);
    }
    design_of(&set)
}

fn fem_missing(files: &[(&str, &str)]) -> Result<(), Vec<String>> {
    let d = structure(files);
    let resolved = fune_model::resolve(&d);
    let ctx = Context::bare(&d, &resolved);
    match project_json("structure.modal_fem", &ctx) {
        Ok(_) => Ok(()),
        Err(ProjectionError::Missing(m)) => Err(m.into_vec().into_iter().map(|x| x.path).collect()),
        Err(e) => panic!("{e}"),
    }
}

/// パネルの `mass` に読めない単位を書けば、密度から出した質量に替えず、`mass` を名指しする。
#[test]
fn an_unreadable_panel_mass_is_a_missing_input() {
    let plate = format!("{PLATE}mass = {{ value = 1.0, unit = \"bogus\" }}\n");
    let r = fem_missing(&[
        ("parts/P.toml", &plate),
        ("conditions/launch.toml", CLAMP_X),
    ]);
    assert!(r.unwrap_err().iter().any(|p| p == "P.mass"));
}

/// フレームの `member_wall` に読めない単位を書けば、中実断面にせず `member_wall` を名指しする。
#[test]
fn an_unreadable_member_wall_is_a_missing_input() {
    let frame = "kind = \"structure\"\n[attr]\nsize = { x = 0.1, y = 0.2, z = 0.3, unit = \"m\" }\nmaterial = \"beam\"\nmember_width = { value = 6.0, unit = \"mm\" }\nmember_wall = { value = 1.0, unit = \"furlongs\" }\nmass = { value = 0.3, unit = \"kg\" }\n";
    let r = fem_missing(&[
        ("parts/P.toml", PLATE),
        ("parts/F.toml", frame),
        ("conditions/launch.toml", CLAMP_X),
    ]);
    assert!(r.unwrap_err().iter().any(|p| p == "F.member_wall"));
}

/// 次元の違う単位（質量に長さ、断面寸法に質量）は、読める単位でも別の量として解析へ渡さず、欄を名指しする。
#[test]
fn a_panel_mass_and_a_member_size_with_the_wrong_dimension_are_missing_inputs() {
    let plate = format!("{PLATE}mass = {{ value = 1.0, unit = \"m\" }}\n");
    let r = fem_missing(&[
        ("parts/P.toml", &plate),
        ("conditions/launch.toml", CLAMP_X),
    ]);
    assert!(r.unwrap_err().iter().any(|p| p == "P.mass"));
    let frame = "kind = \"structure\"\n[attr]\nsize = { x = 0.1, y = 0.2, z = 0.3, unit = \"m\" }\nmaterial = \"beam\"\nmember_width = { value = 6.0, unit = \"kg\" }\nmember_wall = { value = 1.0, unit = \"s\" }\nmass = { value = 0.3, unit = \"kg\" }\n";
    let r = fem_missing(&[
        ("parts/P.toml", PLATE),
        ("parts/F.toml", frame),
        ("conditions/launch.toml", CLAMP_X),
    ]);
    let missing = r.unwrap_err();
    assert!(missing.iter().any(|p| p == "F.member_width"), "{missing:?}");
    assert!(missing.iter().any(|p| p == "F.member_wall"), "{missing:?}");
}

/// フレームは質量を明示して使うので、材料の密度は要らない（密度の無い材料でも不足にならない）。
#[test]
fn a_frame_does_not_need_a_density() {
    let frame = "kind = \"structure\"\n[attr]\nsize = { x = 0.1, y = 0.2, z = 0.3, unit = \"m\" }\nmaterial = \"beam\"\nmember_width = { value = 6.0, unit = \"mm\" }\nmass = { value = 0.3, unit = \"kg\" }\n";
    let r = fem_missing(&[
        ("parts/P.toml", PLATE),
        ("parts/F.toml", frame),
        ("conditions/launch.toml", CLAMP_X),
    ]);
    assert_eq!(r, Ok(()));
}

/// 軸がゼロの関節は、走査から黙って外さず、関節を名指しした不足入力にする。
#[test]
fn a_zero_joint_axis_is_a_missing_input() {
    let mut d = demo();
    let id = d
        .parts
        .iter()
        .find(|(_, p)| p.joint.is_some())
        .map(|(id, _)| id.clone())
        .expect("the demo has a joint");
    let joint = d.parts.get_mut(&id).unwrap().joint.as_mut().unwrap();
    joint.axis = Vector3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        unit: None,
        frame: None,
    };
    let missing = missing_paths(&d, "structure.interference");
    assert!(
        missing.iter().any(|p| p.starts_with(id.as_str())),
        "{id}: {missing:?}"
    );
}

/// 読めない単位の固定角は 0 とみなさず、読めない範囲は 0 から 0 とみなさない（#837）。関節を使うどの解析でも、関節を持つ部品を
/// 名指しする。角度を書かない関節は、これまでどおり 0 で計算する。
#[test]
fn an_unreadable_joint_angle_or_range_is_a_missing_input() {
    use fune_model::design::{Joint, JointLaw};
    let id = "SAP_PY";
    let with = |edit: &dyn Fn(&mut Joint)| {
        let mut d = demo();
        edit(d.parts.get_mut(id).unwrap().joint.as_mut().unwrap());
        d
    };
    let fixed = |angle: Option<Quantity>| {
        with(&move |j| {
            *j = Joint::new(j.axis.clone(), JointLaw::Fixed);
            j.angle = angle.clone();
        })
    };
    let ranged = |unit: &str| {
        with(&|j| {
            j.range = Some(RangeValue {
                min: -10.0,
                max: 10.0,
                unit: unit.to_owned(),
            })
        })
    };
    let angle_readers = [
        "orbit.decay",
        "power.orbit_generation",
        "structure.interference",
        "structure.cone_clearance",
        "thermal.steady",
    ];
    for unit in ["furlong", "kg"] {
        let bad_angle = fixed(Some(Quantity::new(60.0, unit)));
        let bad_range = ranged(unit);
        for analysis in angle_readers {
            assert_eq!(missing_paths(&bad_angle, analysis), [id], "{analysis}");
            assert_eq!(missing_paths(&bad_range, analysis), [id], "{analysis}");
        }
        // 固定した関節の範囲も、読めなければどの解析でも同じ
        let mut fixed_range = ranged(unit);
        let joint = fixed_range.parts.get_mut(id).unwrap().joint.as_mut();
        joint.unwrap().law = JointLaw::Fixed;
        for analysis in angle_readers {
            assert_eq!(missing_paths(&fixed_range, analysis), [id], "{analysis}");
        }
        assert_eq!(
            missing_paths(&fixed_range, "structure.mass_properties"),
            [id]
        );
        // 質量特性も固定角を見出しに使う（#852）
        let analysis = "structure.mass_properties";
        assert_eq!(missing_paths(&bad_angle, analysis), [id]);
        assert_eq!(missing_paths(&bad_range, analysis), [id]);
        // 抗力の面積が書かれていれば、高度低下は質量の合計だけを使い、関節の角度を読まない
        let mut written_area = bad_angle.clone();
        let orbit = written_area.conditions.orbit.as_mut().unwrap();
        orbit.decay.get_or_insert_default().drag_area = Some(Quantity::new(0.06, "m^2"));
        assert!(missing_paths(&written_area, "orbit.decay").is_empty());
    }
    for good in [
        fixed(None),
        fixed(Some(Quantity::new(60.0, "deg"))),
        ranged("deg"),
    ] {
        for analysis in angle_readers {
            assert!(missing_paths(&good, analysis).is_empty(), "{analysis}");
        }
    }
}

/// 別の次元の単位で書いた `mass`（長さなど）は、質量として通さず、部品を名指しした不足入力になる（質量特性・荷重・固有振動で共有）。
#[test]
fn a_mass_with_the_wrong_dimension_is_a_missing_input() {
    let mut d = demo();
    set_value(&mut d, "OBC", "mass", scalar(1.0, "m"));
    let paths = missing_paths(&d, "structure.mass_properties");
    assert!(paths.iter().any(|p| p == "OBC.mass"), "{paths:?}");
}

fn range(unit: &str) -> Value {
    Value::Range(RangeValue {
        min: 20.0,
        max: 25.0,
        unit: unit.into(),
    })
}

/// 任意の値（既定値や「無い」で計算を続けられる値）でも、書かれているのに読めなければ（未知の単位・次元違い）、
/// 使う解析は部品の欄だけを名指しする（#807）。
#[test]
fn an_unreadable_optional_value_is_a_missing_input() {
    for (part, attr, analysis) in [
        ("BAT", "charge_efficiency", "power.energy_balance"),
        ("BAT", "discharge_efficiency", "power.energy_balance"),
        ("BAT", "charge_efficiency", "power.sizing"),
        ("SP_PX", "packing_factor", "power.orbit_generation"),
        ("SP_PX", "eol_factor", "power.orbit_generation"),
        ("SP_PX", "cell_voltage", "power.sizing"),
        ("SP_PX", "cell_current", "power.sizing"),
        ("OBC", "storage_capacity", "cdh.data_budget"),
        ("EPT", "rated_firings", "propulsion.thruster_usage"),
        ("EPT", "min_impulse_bit", "propulsion.thruster_usage"),
        ("EPT", "rated_total_impulse", "propulsion.thruster_usage"),
        ("EPT", "rated_firing_time", "propulsion.thruster_usage"),
        ("EPT", "power", "propulsion.maneuvers"),
        ("XE_TANK", "propellant_density", "propulsion.propellant"),
        ("XE_TANK", "propellant_mass", "propulsion.propellant"),
        ("PANEL_PX", "area", "thermal.steady"),
        ("EPT", "absorptivity", "thermal.steady"),
        ("EPT", "emissivity", "thermal.steady"),
    ] {
        for unit in ["furlong", "kg*m"] {
            let mut d = demo();
            set_value(&mut d, part, attr, scalar(0.5, unit));
            let missing = missing_paths(&d, analysis);
            assert_eq!(missing, [format!("{part}.{attr}")], "{analysis}: {unit}");
        }
    }
}

/// 設定温度と温度範囲が読めなければ、サーモスタットの無いヒータや判定の無い部品にせず、部品の欄を名指しする。
#[test]
fn an_unreadable_temperature_range_is_a_missing_input() {
    for (part, attr) in [
        ("HTR_BAT", "setpoint"),
        ("BAT", "temp_op"),
        ("BAT", "temp_survival"),
        ("BAT", "temp_perf"),
    ] {
        for bad in [range("furlong"), range("W"), scalar(20.0, "degC")] {
            let mut d = demo();
            set_value(&mut d, part, attr, bad.clone());
            for id in ["thermal.steady", "thermal.transient"] {
                let missing = missing_paths(&d, id);
                assert_eq!(missing, [format!("{part}.{attr}")], "{id}: {bad:?}");
            }
        }
    }
}

/// 読めない値は、それを使わない解析を止めない（スラスタの定格・噴射の電力は推薬の計算に、搭載容量は送信の収支に使わない）。
#[test]
fn an_unreadable_value_does_not_stop_the_analyses_that_do_not_use_it() {
    let mut d = demo();
    for (part, attr) in [
        ("EPT", "rated_firings"),
        ("EPT", "rated_total_impulse"),
        ("EPT", "power"),
        ("OBC", "storage_capacity"),
    ] {
        set_value(&mut d, part, attr, scalar(-1.0, "furlong"));
    }
    for id in [
        "propulsion.propellant",
        "propulsion.dv_budget",
        "propulsion.mass_properties",
        "propulsion.orbit_history",
        "comm.data_throughput",
    ] {
        assert_eq!(missing_paths(&d, id), [""; 0], "{id}");
    }
    let missing = missing_paths(&d, "propulsion.maneuvers");
    assert_eq!(missing, ["EPT.power"]);
}

/// 書かれていないだけの任意の値は、これまでどおり不足にしない（部品と、部品が参照するカタログ品の両方から除く）。
#[test]
fn an_optional_value_that_is_not_written_is_not_missing() {
    let mut d = demo();
    for (part_id, attr) in [
        ("BAT", "charge_efficiency"),
        ("BAT", "discharge_efficiency"),
        ("BAT", "temp_op"),
        ("SP_PX", "packing_factor"),
        ("SP_PX", "eol_factor"),
        ("EPT", "rated_firings"),
        ("EPT", "min_impulse_bit"),
        ("EPT", "rated_total_impulse"),
        ("EPT", "rated_firing_time"),
        ("EPT", "power"),
        ("HTR_BAT", "setpoint"),
    ] {
        let part = d.parts.get_mut(part_id).unwrap();
        part.attr.remove(attr);
        if let Some(item) = part.catalog.as_ref().and_then(|c| d.catalog.get_mut(c)) {
            item.attr.remove(attr);
        }
        let resolved = fune_model::resolve(&d);
        assert!(!written(&resolved.parts[part_id], attr), "{part_id}.{attr}");
    }
    for id in [
        "power.energy_balance",
        "power.orbit_generation",
        "power.sizing",
        "propulsion.maneuvers",
        "propulsion.thruster_usage",
        "thermal.steady",
    ] {
        assert!(missing_paths(&d, id).is_empty(), "{id}");
    }
}

/// 負の定格の噴射回数は、「定格なし」にせず不足入力にする。
#[test]
fn a_negative_rated_firing_count_is_a_missing_input() {
    let mut d = demo();
    set_value(&mut d, "EPT", "rated_firings", scalar(-1.0, ""));
    let missing = missing_paths(&d, "propulsion.thruster_usage");
    assert_eq!(missing, ["EPT.rated_firings"]);
}
