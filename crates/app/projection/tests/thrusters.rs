//! スラスタの射影: RCS の入力（アンロード時間・1 日の推薬）と、モードで噴射するスラスタの推力誤差。
//! デモ（fixtures/demo-6u）の写しにスラスタを足して確かめる。

use fune_model::design::StateAssign;
use fune_projection::Context;
use std::path::Path;

/// デモの写しにスラスタ THR_1 を足して読み込む。`tmp` は写しを置く場所。
fn demo_with_thruster(tmp: &Path) -> fune_model::Design {
    use fune_ops::{ApplyOptions, apply};
    let root = tmp.join("demo-6u");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"),
        &root,
    );
    apply(&root, &thruster_ops(), &ApplyOptions::default()).unwrap();
    fune_store::load(&root).unwrap().design
}

/// デモに -Z パネルのスラスタ THR_1（+Y 向き、質量 50 g）を足す Op。
fn thruster_ops() -> Vec<fune_ops::Op> {
    use fune_model::value::{Value, Vector3};
    use fune_ops::Op;
    let v = |t: &str, d: serde_json::Value| -> Value {
        serde_json::from_value(serde_json::json!({ "type": t, "data": d })).unwrap()
    };
    let scalar = |value: f64, unit: &str| {
        v(
            "scalar",
            serde_json::json!({ "value": value, "unit": unit }),
        )
    };
    let set = |attr: &str, value: Value| Op::SetValue {
        part: "THR_1".into(),
        attr: attr.into(),
        state: None,
        value,
        from: None,
    };
    vec![
        Op::CreatePart {
            id: "THR_1".into(),
            group: Some("aocs".into()),
            group_under: vec![],
            catalog: None,
            kind: Some("thruster".into()),
            count: None,
            label: None,
            mode_state: None,
        },
        set("mass", scalar(50.0, "g")),
        set("thrust", scalar(10.0, "mN")),
        set("isp", scalar(60.0, "s")),
        set("direction", Value::Vec3(Vector3::unitless(0.0, 1.0, 0.0))),
        Op::Place {
            part: "THR_1".into(),
            on: Some("PANEL_MZ".into()),
            point: None,
            position: Some(Vector3 {
                x: 40.0,
                y: 0.0,
                z: 0.0,
                unit: Some("mm".into()),
                frame: None,
            }),
            orientation: None,
            configuration: None,
        },
    ]
}

/// スラスタを足すと、取付をたどった機体座標の位置・向きと、重心が入力に入る。
#[test]
fn unload_time_projects_thrusters_in_body_frame() {
    use sat_astro::math::Vec3;
    let tmp = tempfile::tempdir().unwrap();
    let design = demo_with_thruster(tmp.path());
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, None).unwrap();
    let input = fune_projection::aocs::unload_time(&ctx).unwrap();
    let t = &input.thrusters[0];
    let (origin, q) = fune_projection::pose::body_pose(&resolved, "PANEL_MZ").unwrap();
    let expected = origin + q.rotate(Vec3::new(0.04, 0.0, 0.0));
    assert!(
        (t.position - expected).norm() < 1e-12,
        "{:?} vs {expected:?}",
        t.position
    );
    assert!((t.direction - q.rotate(Vec3::new(0.0, 1.0, 0.0))).norm() < 1e-12);
    assert!((t.thrust.value() - 0.010).abs() < 1e-15);
    assert!(input.center_of_mass.is_some());
    let out =
        sat_analysis::catalog::run_json("aocs.unload_time", serde_json::to_value(&input).unwrap())
            .unwrap();
    assert!(out["rcs"].is_object(), "{out}");
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// MISSION モードで時間の 10 % 噴射すると、そのモードの RW の入力に推力誤差（噴射の割合と重心）が入り、
/// 解析の擾乱の種類に推力誤差が出る。スラスタがあれば RCS で捨てる 1 日の推薬と ΔV 換算も出る。
#[test]
fn rw_unloading_sees_thrust_misalignment_in_firing_modes() {
    let tmp = tempfile::tempdir().unwrap();
    let mut design = demo_with_thruster(tmp.path());
    let mut assign = StateAssign::new("off");
    assign.duty.insert("on".to_owned(), 0.1);
    design
        .modes
        .get_mut("MISSION")
        .unwrap()
        .states
        .insert("THR_1".into(), assign);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let mp = fune_projection::structure::summary(&ctx, &mut fune_projection::MissingInputs::new())
        .unwrap();
    let input = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION")).unwrap();
    let thrust = input.spacecraft.thrust.as_ref().unwrap();
    assert_eq!(thrust.firing.len(), 1);
    assert!((thrust.firing[0].firing_fraction.value() - 0.1).abs() < 1e-15);
    assert!((thrust.center_of_mass - mp.center_of_mass).norm() < 1e-15);
    let rcs = input.rcs.as_ref().unwrap();
    assert!((rcs.mass.value() - mp.total_mass.value()).abs() < 1e-12);
    let out =
        sat_analysis::catalog::run_json("aocs.rw_unloading", serde_json::to_value(&input).unwrap())
            .unwrap();
    let kinds: Vec<&str> = out["disturbances"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["key"].as_str().unwrap())
        .collect();
    assert_eq!(kinds.last(), Some(&"thrust"));
    assert!(
        out["rcs_unloading"]["momentum_per_day"].as_f64().unwrap() > 0.0,
        "{out}"
    );
    // 噴射しないモードでは推力誤差を入れない（RCS の推薬は求める）
    let safe = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("SAFE")).unwrap();
    assert!(safe.spacecraft.thrust.is_none());
    assert!(safe.rcs.is_some());
}

/// 員数 2 の RW・MTQ・スラスタは、1 台の 2 倍の容量・双極子・推力として解析の入力に渡る。
/// 角運動量のアンロード時間を決める最大のホイールは 1 台の値のまま。
#[test]
fn actuator_count_scales_wheels_dipoles_and_thrust() {
    let tmp = tempfile::tempdir().unwrap();
    let base = demo_with_thruster(tmp.path());
    let mut design = base.clone();
    design.parts.get_mut("RW_X").unwrap().count = 2;
    design.parts.get_mut("MTQ_X").unwrap().count = 2;
    design.parts.get_mut("THR_1").unwrap().count = 2;
    let (r0, r1) = (fune_model::resolve(&base), fune_model::resolve(&design));
    let one = fune_projection::aocs::unload_time(&Context::new(&base, &r0, None).unwrap()).unwrap();
    let two =
        fune_projection::aocs::unload_time(&Context::new(&design, &r1, None).unwrap()).unwrap();
    let dipole = |i: &sat_analysis::aocs::UnloadTimeInput, id: &str| {
        i.magnetorquers
            .iter()
            .find(|m| m.id == id)
            .unwrap()
            .max_dipole
            .value()
    };
    assert!((dipole(&two, "MTQ_X") - 2.0 * dipole(&one, "MTQ_X")).abs() < 1e-12);
    assert!((dipole(&two, "MTQ_Y") - dipole(&one, "MTQ_Y")).abs() < 1e-12);
    assert!(
        (two.thrusters[0].thrust.value() - 2.0 * one.thrusters[0].thrust.value()).abs() < 1e-15
    );
    // アンロード時間の基準は「最大の 1 台」なので、ホイールは足し合わせない
    let wheel = |i: &sat_analysis::aocs::UnloadTimeInput, id: &str| {
        i.wheels
            .iter()
            .find(|w| w.id == id)
            .unwrap()
            .max_momentum
            .value()
    };
    assert!((wheel(&two, "RW_X") - wheel(&one, "RW_X")).abs() < 1e-15);
    // 姿勢変更・RW の容量は同じ軸の 2 台分（台ごとのホイールとして渡り、配分行列にも 2 列入る）
    let slew = |d: &fune_model::Design, r: &fune_model::resolve::Resolved| {
        let ctx = Context::new(d, r, None).unwrap();
        fune_projection::aocs::slew_time(&ctx).unwrap()
    };
    let (s0, s1) = (slew(&base, &r0), slew(&design, &r1));
    let x_capacity = |i: &sat_analysis::aocs::SlewTimeInput| {
        let limits: Vec<f64> = i.wheels.iter().map(|w| w.max_momentum.value()).collect();
        sat_analysis::aocs::wheels::WheelSet::new(&i.wheels)
            .unwrap()
            .capacity_along(sat_astro::math::Vec3::X, &limits)
    };
    assert!((x_capacity(&s1) - 2.0 * x_capacity(&s0)).abs() < 1e-15);
}

/// 写しの設計に、部品 `from` の複製 `id` を足す（同じ親・同じ姿勢・同じ値）。
fn clone_part(design: &mut fune_model::Design, from: &str, id: &str) {
    let mut p = design.parts.get(from).unwrap().clone();
    p.id = id.into();
    design.parts.insert(id.into(), p);
}

/// モード MISSION の割り当てに、冷予備で使える台数が 0（`active = 0`）の部品 `id`（員数 `count`）を置く。
fn assign_none_active(design: &mut fune_model::Design, id: &str, count: u32) {
    use fune_model::design::Redundancy;
    let p = design.parts.get_mut(id).unwrap();
    p.count = count;
    p.redundancy = Redundancy::Cold;
    let mut assign = StateAssign::new("off");
    assign.active = Some(0);
    design
        .modes
        .get_mut("MISSION")
        .unwrap()
        .states
        .insert(id.into(), assign);
}

/// 使える台数が 0 のホイールは入力に入れない。入れると容量 0 のホイールを解析が拒み、別の正常なホイールがあっても失敗する。
#[test]
fn a_wheel_with_no_units_in_use_is_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let mut design = demo_with_thruster(tmp.path());
    clone_part(&mut design, "RW_X", "RW_X2");
    assign_none_active(&mut design, "RW_X2", 2);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let input = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION")).unwrap();
    let ids: Vec<&str> = input.wheels.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, ["RW_X", "RW_Y", "RW_Z"]);
    sat_analysis::catalog::run_json("aocs.rw_unloading", serde_json::to_value(&input).unwrap())
        .unwrap();
}

/// 使える台数が 0 のスラスタは、推力 0 のスラスタとして残さず集約結果から除く（残すと推力 0 を解析が拒み、別の稼働スラスタがあっても失敗する）。
#[test]
fn a_thruster_with_no_units_in_use_is_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let mut design = demo_with_thruster(tmp.path());
    clone_part(&mut design, "THR_1", "THR_2");
    assign_none_active(&mut design, "THR_2", 3);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let input = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION")).unwrap();
    let rcs = input.rcs.as_ref().unwrap();
    let ids: Vec<&str> = rcs.thrusters.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["THR_1"]);
    sat_analysis::catalog::run_json("aocs.rw_unloading", serde_json::to_value(&input).unwrap())
        .unwrap();
}

/// 同じ軸に並ぶ複数台のホイールの容量は、個別の機器を並べたときと同じ（員数も配分行列の列に入る）。
/// X 軸に員数 2 の部品と 1 台の部品があれば、X 軸の容量は 3 台分。
#[test]
fn wheel_counts_enter_the_distribution_matrix() {
    use sat_analysis::aocs::wheels::WheelSet;
    use sat_astro::math::Vec3;
    let tmp = tempfile::tempdir().unwrap();
    let mut design = demo_with_thruster(tmp.path());
    clone_part(&mut design, "RW_X", "RW_X2");
    design.parts.get_mut("RW_X").unwrap().count = 2;
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, None).unwrap();
    let mut m = fune_projection::MissingInputs::new();
    let wheels = fune_projection::aocs::wheels(&ctx, &mut m);
    assert_eq!(wheels.len(), 5);
    let limits: Vec<f64> = wheels.iter().map(|w| w.max_momentum.value()).collect();
    let unit = limits[0];
    let capacity = WheelSet::new(&wheels)
        .unwrap()
        .capacity_along(Vec3::X, &limits);
    assert!(
        (capacity - 3.0 * unit).abs() < 1e-12 * unit,
        "{capacity} vs {unit}"
    );
}

/// 蝕の割り当てだけが誤っているとき、その診断を捨てず、不足入力として返す（「蝕では噴射しない」と読み替えない）。
#[test]
fn an_invalid_eclipse_assignment_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let mut design = demo_with_thruster(tmp.path());
    let mut sunlit = StateAssign::new("off");
    sunlit.duty.insert("on".to_owned(), 0.1);
    let mut eclipse = StateAssign::new("off");
    eclipse.duty.insert("on".to_owned(), 1.2);
    let mode = design.modes.get_mut("MISSION").unwrap();
    mode.states.insert("THR_1".into(), sunlit);
    mode.eclipse.insert("THR_1".into(), eclipse);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let missing = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION")).unwrap_err();
    assert!(
        missing
            .into_vec()
            .iter()
            .any(|m| m.reason.contains("Thruster state assignment")),
    );
}

/// 噴射の割合は、モードの割り当ての `active` と予備機の状態を見る（員数は `counted_states` と同じ）。
#[test]
fn thrust_disturbance_follows_active_units_and_cold_spare() {
    use fune_model::design::Redundancy;
    let tmp = tempfile::tempdir().unwrap();
    let mut design = demo_with_thruster(tmp.path());
    {
        let p = design.parts.get_mut("THR_1").unwrap();
        p.count = 3;
        p.redundancy = Redundancy::Cold;
    }
    let mut assign = StateAssign::new("off");
    assign.duty.insert("on".to_owned(), 0.1);
    assign.active = Some(2);
    design
        .modes
        .get_mut("MISSION")
        .unwrap()
        .states
        .insert("THR_1".into(), assign);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let input = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION")).unwrap();
    let f = &input.spacecraft.thrust.as_ref().unwrap().firing[0];
    // 稼働 2 台が時間の 10 % 噴射する。冷予備の 1 台は停止
    let effective = f.thruster.thrust.value() * f.firing_fraction.value();
    assert!((effective - 2.0 * 0.010 * 0.1).abs() < 1e-15, "{effective}");
}

/// 員数ぶんのホイールを 1 台ずつ作るので、台数が上限を超える部品は展開せず、員数の欄を名指しした不足入力にする（資源を使い切らない）。
#[test]
fn an_excessive_wheel_count_is_a_missing_input_not_an_expansion() {
    let tmp = tempfile::tempdir().unwrap();
    let mut design = demo_with_thruster(tmp.path());
    design.parts.get_mut("RW_X").unwrap().count = 100_000;
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let missing = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION")).unwrap_err();
    assert!(
        missing.into_vec().iter().any(|m| m.path == "RW_X.count"),
        "RW_X.count should be named"
    );
}

/// 稼働 0 台でも、噴射の状態の warm 予備機は噴射する。推力擾乱から落とさない（落とすと取付のモーメントアームによるトルクが消える）。
#[test]
fn a_firing_warm_spare_stays_in_the_thrust_disturbance() {
    use fune_model::design::Redundancy;
    let tmp = tempfile::tempdir().unwrap();
    let mut design = demo_with_thruster(tmp.path());
    {
        let p = design.parts.get_mut("THR_1").unwrap();
        p.count = 2;
        p.redundancy = Redundancy::Warm;
    }
    let mut assign = StateAssign::new("off");
    assign.active = Some(0);
    assign.spare_state = Some("on".to_owned());
    design
        .modes
        .get_mut("MISSION")
        .unwrap()
        .states
        .insert("THR_1".into(), assign);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let input = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION")).unwrap();
    let f = &input.spacecraft.thrust.as_ref().unwrap().firing[0];
    // 予備 2 台が常時噴射する
    let effective = f.thruster.thrust.value() * f.firing_fraction.value();
    assert!((effective - 2.0 * 0.010).abs() < 1e-15, "{effective}");
}

/// モードの蝕の上書きで蝕の中だけ噴射するスラスタは、日照中の噴射が 0 でも推力誤差に入り（蝕の中の噴射を別に渡す）、
/// 出力のトルクは日照率で変わる。上書きが無いモードは、これまでどおり日照中と蝕の中で同じ。
#[test]
fn a_thruster_firing_only_in_eclipse_is_a_thrust_disturbance_in_eclipse() {
    let tmp = tempfile::tempdir().unwrap();
    let mut design = demo_with_thruster(tmp.path());
    let mut off = StateAssign::new("off");
    off.duty.clear();
    let mut firing = StateAssign::new("off");
    firing.duty.insert("on".to_owned(), 0.2);
    let mode = design.modes.get_mut("MISSION").unwrap();
    mode.states.insert("THR_1".into(), off);
    mode.eclipse.insert("THR_1".into(), firing);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let input = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION")).unwrap();
    let thrust = input
        .spacecraft
        .thrust
        .as_ref()
        .expect("a thrust disturbance");
    assert!(thrust.firing.is_empty());
    let eclipse = thrust
        .eclipse_firing
        .as_ref()
        .expect("the eclipse override");
    assert_eq!(eclipse.len(), 1);
    assert!((eclipse[0].firing_fraction.value() - 0.2).abs() < 1e-15);
}

/// 固定の関節の上のスラスタは、重心と同じ姿勢に置く（#852）: 取り付けた -Z パネルを z 軸まわりに 90° 回すと、位置は支点の
/// まわりに、向きは +y から −x に回る（パネルの姿勢は回転なし）。
#[test]
fn a_thruster_on_a_fixed_joint_turns_with_the_mass() {
    use fune_model::design::{Joint, JointLaw};
    use fune_model::value::{Quantity, Vector3};
    use sat_astro::math::Vec3;
    let tmp = tempfile::tempdir().unwrap();
    let mut design = demo_with_thruster(tmp.path());
    let input = |d: &fune_model::Design| {
        let resolved = fune_model::resolve(d);
        let ctx = Context::new(d, &resolved, None).unwrap();
        fune_projection::aocs::unload_time(&ctx).unwrap()
    };
    let resolved = fune_model::resolve(&design);
    let (pivot, q) = fune_projection::pose::body_pose(&resolved, "PANEL_MZ").unwrap();
    let axis = q.rotate(Vec3::Z);
    let written = input(&design);
    let mut joint = Joint::new(Vector3::unitless(0.0, 0.0, 1.0), JointLaw::Fixed);
    joint.angle = Some(Quantity::new(90.0, "deg"));
    design.parts.get_mut("PANEL_MZ").unwrap().joint = Some(joint);
    let turned = input(&design);
    let (a, b) = (&written.thrusters[0], &turned.thrusters[0]);
    // 軸に垂直なベクトルを 90° 回すと 軸 × ベクトル
    let arm = a.position - pivot;
    let along = axis * arm.dot(axis);
    assert!((arm - along).norm() > 0.03);
    let expected = pivot + along + axis.cross(arm);
    assert!((b.position - expected).norm() < 1e-12);
    assert!((b.direction - axis.cross(a.direction)).norm() < 1e-12);
    assert!((turned.center_of_mass.unwrap() - written.center_of_mass.unwrap()).norm() > 1e-6);
}
