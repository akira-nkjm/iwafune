//! AOCS の射影: `aocs.rw_unloading`・`aocs.unload_time`・`aocs.sensor_fov`・`aocs.slew_time`。慣性・重心・質量は structure の射影から sat-analysis で求める。
//! スラスタ（RCS と推力誤差）は [`thrust`]。

use crate::context::{Context, mode_def};
use crate::missing::MissingInputs;
use crate::parts::{self, SENSOR_ROLES, by_role, direction_body};
use crate::quantity::{setting, setting_opt, vec_qty};
use crate::{body_boxes, mass_geometry, pose, timeline};
use fune_model::Target;
use fune_model::builtin::Role;
use fune_model::design::setting_dims as dims;
use fune_model::path::SettingPath;
use sat_analysis::aocs::disturbance::{
    DisturbanceGeometry, DisturbanceJointEnvelope, DisturbanceSpacecraft, DisturbanceSurface,
};
use sat_analysis::aocs::sensor_fov::{SensorFovSensor, SensorFovTarget, SensorFovTargetLimit};
use sat_analysis::aocs::unload_time::{UnloadTimeField, UnloadTimeMtq};
use sat_analysis::aocs::wheels::RwWheel;
use sat_analysis::aocs::{RwUnloadingInput, SensorFovInput, SlewTimeInput, UnloadTimeInput};
use sat_analysis::modes::{Population, active_units};
use sat_analysis::spec::SamplingSpan;
use sat_analysis::structure::interference::InterferenceBox;
use sat_analysis::structure::mass_properties::MassPropertiesSummary;
use sat_analysis::structure::mass_properties::attitude::AttitudeMassProperties;
use sat_astro::math::Vec3;
use sat_units::typed::{
    Angle, AngularMomentum, Area, Fraction, Length, MagneticDipoleMoment, Qty, Time, Torque,
};

mod thrust;

fn settings<'a>(ctx: &'a Context<'_>) -> Option<&'a fune_model::design::AocsSettings> {
    ctx.aocs_settings()
}

/// モード `mode` で使える台数（員数）。冗長のない部品は `count`、冗長のある部品はモードの割り当ての `active`（省略時は全台）。
/// 稼働台と予備機の分けと検査は `sat_analysis::modes::active_units` が持つ（`counted_states` と同じ。予備機は容量や推力に数えない）。
/// 指定が不正（`active` が `count` を超える、など）なら不足入力に記録して `None`（その部品は集約から除く）。
pub(crate) fn usable_units(
    ctx: &Context<'_>,
    p: &fune_model::resolve::ResolvedPart,
    mode: Option<&str>,
    m: &mut MissingInputs,
) -> Option<u32> {
    let def = mode.and_then(|id| ctx.mode(id)).map(mode_def);
    let population = Population {
        count: p.count_or_one(),
        redundancy: parts::redundancy(p),
        states: &p.states,
    };
    let assignment = def.as_ref().and_then(|d| d.assignment(&p.id));
    match active_units(assignment, population) {
        Ok(units) => Some(units),
        Err(e) => {
            m.push(
                Target::mode(mode.unwrap_or_default(), Some(&p.id)),
                format!("Number of units in use ({e})"),
            );
            None
        }
    }
}

/// 同じ部品を `units` 台まとめた値（同じ軸・同じ取付の同一機器は、容量・双極子・推力・流量が台数に比例する）。
pub(crate) fn times<D: sat_units::typed::Dimension>(q: Qty<D>, units: u32) -> Qty<D> {
    Qty::from_raw(q.value() * f64::from(units))
}

/// 1 つの部品から 1 台ずつ作るホイールの台数の上限（配分行列は台数ぶんの列を持つので、員数をそのまま展開しない）。
const MAX_WHEEL_UNITS: u32 = 256;

/// リアクションホイール（role = reaction_wheel）。同じ部品の員数分（`usable_units`）は、台ごとに 1 台あたりの値を持つホイールとして渡す
/// （配分行列にも台数が入る。2 台以上は ID を `<部品>#<通し番号>` にする）。使える台数が 0 の部品は含めない。
pub fn wheels(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<RwWheel> {
    wheels_in_mode(ctx, timeline::case_mode_id(ctx).as_deref(), true, m)
}

/// `wheels` のモード指定版。`combined = false` なら部品ごとに 1 台あたりの値の 1 つ（最大の 1 台で決まるアンロード時間用）。
/// どちらでも、使える台数（`usable_units`）が 0 の部品は含めず、台数の指定の誤りは不足入力に記録する。
fn wheels_in_mode(
    ctx: &Context<'_>,
    mode: Option<&str>,
    combined: bool,
    m: &mut MissingInputs,
) -> Vec<RwWheel> {
    let (mut any_part, mut incomplete) = (false, false);
    let out: Vec<RwWheel> = by_role(ctx, Role::ReactionWheel)
        .flat_map(|p| {
            any_part = true;
            // 使える台数が 0 の部品は、値を読まずに除く（使わない部品の値の不足で解析を止めない）
            let usable = usable_units(ctx, p, mode, m);
            if usable == Some(0) {
                return Vec::new();
            }
            let why = "Reaction wheel values";
            let axis = direction_body(ctx, p, "spin_axis", "Spin axis (part frame)", m);
            let h = parts::part_qty::<AngularMomentum>(ctx, p, "max_momentum", why, m);
            let t = parts::part_qty::<Torque>(ctx, p, "max_torque", why, m);
            let usable = usable.unwrap_or_else(|| {
                incomplete = true;
                0
            });
            // まとめないとき（アンロード時間）も、使える台数が 0 の部品は除き、残す部品は 1 台あたりの値の 1 つ
            let units = if combined { usable } else { usable.min(1) };
            let (Some(axis), Some(h), Some(t)) = (axis, h, t) else {
                incomplete = true;
                return Vec::new();
            };
            // 台数ぶんのホイールを 1 台ずつ作るので、作る前に台数の上限を確かめる（巨大な員数で資源を使い切らない）
            if units > MAX_WHEEL_UNITS {
                m.push(
                    Target::attr(&p.id, "count"),
                    format!(
                        "Number of reaction wheel units in use ({units}) exceeds the limit of {MAX_WHEEL_UNITS} per part"
                    ),
                );
                incomplete = true;
                return Vec::new();
            }
            (1..=units)
                .map(|k| RwWheel {
                    id: if units > 1 {
                        format!("{}#{k}", p.id)
                    } else {
                        p.id.clone()
                    },
                    axis,
                    max_momentum: h,
                    max_torque: t,
                })
                .collect()
        })
        .collect();
    // 値の不足や台数の誤りは部品ごとに記録済みなので、重ねて記録しない
    if out.is_empty() && !incomplete {
        let reason = if any_part {
            "No reaction wheel in use in this mode"
        } else {
            "No reaction wheel part (role = reaction_wheel)"
        };
        m.push(Target::any_of_roles(&[Role::ReactionWheel], None), reason);
    }
    out
}

/// 擾乱の計算に使う姿勢系の設定（書かれた面と残留磁気）。
struct DisturbanceSettings {
    aero: Option<DisturbanceSurface>,
    srp: Option<DisturbanceSurface>,
    residual_dipole: Option<Vec3>,
}

/// 擾乱の設定を読む。**質量特性とは別に読む**（質量特性を作れない設計でも、書かれているのに読めない設定を不足入力にするため）。
/// 書かれていない設定は記録しない（部品の箱から出すか、その擾乱を入れない）。
fn disturbance_settings(ctx: &Context<'_>, m: &mut MissingInputs) -> DisturbanceSettings {
    let s = settings(ctx);
    // ベクトルの設定（パスは設定の次元の表の欄から。単位どおりに SI へ直す）
    let cp = |x: Option<&fune_model::value::Vector3>, path: SettingPath, m: &mut MissingInputs| {
        x.and_then(|x| vec_qty::<Length>(Some(x), path, "Centre-of-pressure offset (length)", m))
    };
    let aero_cp = cp(
        s.and_then(|s| s.cp_offset_aero.as_ref()),
        dims::AOCS_CP_OFFSET_AERO.at(&[]),
        m,
    );
    let srp_cp = cp(
        s.and_then(|s| s.cp_offset_srp.as_ref()),
        dims::AOCS_CP_OFFSET_SRP.at(&[]),
        m,
    );
    let aero_area = setting_opt(
        &dims::AOCS_AERO_AREA,
        &[],
        s.and_then(|s| s.aero_area.as_ref()),
        m,
    );
    let srp_area = setting_opt(
        &dims::AOCS_SRP_AREA,
        &[],
        s.and_then(|s| s.srp_area.as_ref()),
        m,
    );
    let surface = |coefficient: Option<f64>, area: Option<Qty<Area>>, cp: Option<Vec3>| {
        coefficient.map(|coefficient| DisturbanceSurface {
            coefficient,
            area,
            cp_offset: cp,
        })
    };
    let aero = surface(s.and_then(|s| s.drag_coefficient), aero_area, aero_cp);
    let srp = surface(s.and_then(|s| s.srp_coefficient), srp_area, srp_cp);
    // 部品の箱から出す面は、質量の無い部品の外形も使う
    if needs_boxes([&aero, &srp]) {
        for p in ctx.parts() {
            mass_geometry::written_size(ctx, p, m);
        }
    }
    DisturbanceSettings {
        aero,
        srp,
        residual_dipole: s.and_then(|s| s.residual_dipole.as_ref()).and_then(|x| {
            vec_qty::<MagneticDipoleMoment>(
                Some(x),
                dims::AOCS_RESIDUAL_DIPOLE.at(&[]),
                "Residual magnetic dipole",
                m,
            )
        }),
    }
}

/// 面積か圧力中心が書かれていない（部品の箱から出す）面があるか。
fn needs_boxes(surfaces: [&Option<DisturbanceSurface>; 2]) -> bool {
    surfaces
        .into_iter()
        .flatten()
        .any(|s| s.area.is_none() || s.cp_offset.is_none())
}

/// 面積か圧力中心が書かれていない面があるとき、それを出すための部品の箱と重心。
fn surface_geometry(
    ctx: &Context<'_>,
    surfaces: [&Option<DisturbanceSurface>; 2],
    center_of_mass: Vec3,
    m: &mut MissingInputs,
) -> Option<DisturbanceGeometry> {
    let derived = needs_boxes(surfaces);
    let boxes = body_boxes::boxes(ctx).boxes;
    if derived && boxes.is_empty() {
        m.push(
            Target::any_part("size"),
            "A part with a size (its box gives the area and the centre of pressure of the aerodynamic and solar-pressure surfaces, unless both are written in the AOCS settings)",
        );
    }
    if !derived {
        return None;
    }
    // 箱は書かれた姿勢で渡し、解析がサンプルごとに関節の角度（`fixed` なら書かれた角度）へ動かす
    let joints = pose::joints_of(ctx, boxes.iter().map(|b| b.id.as_str()).collect(), m);
    Some(DisturbanceGeometry {
        boxes: boxes.into_iter().map(InterferenceBox::from).collect(),
        joints,
        center_of_mass,
    })
}

/// 擾乱の計算に使う機体の性質（慣性・受圧面と圧力中心・残留磁気）。推力誤差は呼び出し側が足す。
fn spacecraft(
    ctx: &Context<'_>,
    settings: DisturbanceSettings,
    summary: &MassPropertiesSummary,
    basis: &AttitudeMassProperties,
    m: &mut MissingInputs,
) -> DisturbanceSpacecraft {
    let DisturbanceSettings {
        aero,
        srp,
        residual_dipole,
    } = settings;
    let geometry = surface_geometry(ctx, [&aero, &srp], summary.center_of_mass, m);
    DisturbanceSpacecraft {
        // 関節があれば、重力傾斜は主慣性モーメントの差が最大の姿勢の慣性、腕は重心の包絡の最悪値（`attitude`）
        inertia: basis.gravity_gradient_inertia,
        aero,
        srp,
        geometry,
        residual_dipole,
        atmosphere: Default::default(),
        density_scale: None,
        thrust: None,
        joint_envelope: basis
            .center_of_mass
            .map(|center_of_mass| DisturbanceJointEnvelope {
                center_of_mass,
                notes: basis.notes.clone(),
            }),
    }
}

/// 取付の根の部品（構体）の外形を渡す。打ち上げの適合の外形（形態を選ばないときの代わり）が使う。
/// 空力・太陽輻射圧のトルクと高度低下は #388 で部品の箱に移った（根の外形は使わない）。
pub(crate) fn reference_box(ctx: &Context<'_>, m: &mut MissingInputs) -> Option<Vec3> {
    let roots = crate::outline::candidates(ctx.resolved);
    let root = match roots.as_slice() {
        [] => return None,
        [root] => root,
        _ => {
            let ids: Vec<_> = roots.iter().map(|p| p.id.as_str()).collect();
            m.push(
                Target::any_part("size"),
                format!(
                    "The body outline is ambiguous: several candidates ({}). Specify the mount relation",
                    ids.join(", ")
                ),
            );
            return None;
        }
    };
    let size = ctx.vec3(root, "size")?;
    let [x, y, z] = crate::outline::body_extents(ctx.resolved, &root.id, size);
    Some(Vec3::new(x, y, z))
}

/// RW の角運動量のうち使ってよい割合（書かれていなければ `None`。既定値は解析が持つ）。
fn usable_momentum_fraction(ctx: &Context<'_>) -> Option<Fraction> {
    settings(ctx)
        .and_then(|s| s.usable_momentum_fraction)
        .map(Fraction::new)
}

/// `aocs.rw_unloading`
pub fn rw_unloading(ctx: &Context<'_>) -> Result<RwUnloadingInput, MissingInputs> {
    rw_unloading_for_mode(ctx, timeline::case_mode_id(ctx).as_deref())
}

/// 明示したモードの姿勢則で RW を評価する入力。ケースの軌道条件は保持する。
/// モードで噴射するスラスタがあれば推力誤差を擾乱に足し、スラスタがあれば RCS で捨てる 1 日の推薬も求める。
pub fn rw_unloading_for_mode(
    ctx: &Context<'_>,
    mode: Option<&str>,
) -> Result<RwUnloadingInput, MissingInputs> {
    let ctx = &ctx.with_joint_mode(mode);
    let mut m = MissingInputs::new();
    let t = timeline::timeline(ctx, mode, None, &mut m);
    let wheels = wheels_in_mode(ctx, mode, true, &mut m);
    let thrusters = thrust::thrusters(ctx, mode, &mut m);
    let attitude = mass_geometry::attitude(ctx, &mut m);
    let disturbance = disturbance_settings(ctx, &mut m);
    let sc = attitude.as_ref().map(|(mp, basis)| DisturbanceSpacecraft {
        thrust: thrust::disturbance(ctx, mode, &thrusters, mp, &mut m),
        ..spacecraft(ctx, disturbance, mp, basis, &mut m)
    });
    let combined = thrust::combined(ctx, mode, &thrusters, &mut m);
    let rcs = attitude
        .as_ref()
        .and_then(|(mp, _)| thrust::rcs(&combined, mp));
    let joint_drive = mass_geometry::joint_drive(ctx, &mut m);
    m.finish(|| {
        Some(RwUnloadingInput {
            timeline: t?,
            spacecraft: sc?,
            wheels,
            usable_momentum_fraction: usable_momentum_fraction(ctx),
            required_unload_interval: None,
            rcs,
            joint_drive,
        })
    })
}

/// 部品はあるのに（`any_part`）、このモードで使える MTQ もスラスタも無ければ（`none_in_use`）、評価しない（空の判定）で済ませず不足入力にする。
fn require_unloading_means(none_in_use: bool, any_part: bool, m: &mut MissingInputs) {
    if none_in_use && any_part {
        m.push(
            Target::any_of_roles(&[Role::Magnetorquer, Role::Thruster], None),
            "No magnetorquer or thruster in use in this mode",
        );
    }
}

/// `aocs.unload_time`: 最大のホイールの使える角運動量を MTQ で捨てる時間。
pub fn unload_time(ctx: &Context<'_>) -> Result<UnloadTimeInput, MissingInputs> {
    unload_time_for_mode(ctx, timeline::case_mode_id(ctx).as_deref())
}

/// 明示したモードで使う機器（ホイール・MTQ・スラスタの台数）でアンロード時間を評価する入力。ケースの軌道条件は保持する。
pub fn unload_time_for_mode(
    ctx: &Context<'_>,
    mode: Option<&str>,
) -> Result<UnloadTimeInput, MissingInputs> {
    let ctx = &ctx.with_joint_mode(mode);
    let mut m = MissingInputs::new();
    // 捨てる角運動量は最大の 1 台の値で決まるので、ホイールは台数でまとめない
    let wheels = wheels_in_mode(ctx, mode, false, &mut m);
    let (mut any_mtq, mut mtq_in_use) = (false, false);
    let mtq: Vec<UnloadTimeMtq> = by_role(ctx, Role::Magnetorquer)
        .filter_map(|p| {
            any_mtq = true;
            // 使える台数が 0 の部品は、値を読まずに除く（双極子 0 の磁気トルカも残さない）
            let units = usable_units(ctx, p, mode, &mut m);
            if units == Some(0) {
                return None;
            }
            // 台数が指定の誤りで決まらない部品、値が読めない部品も、使う手段ではある（集められないだけ）
            mtq_in_use = true;
            let axis = direction_body(ctx, p, "axis", "Dipole direction (part frame)", &mut m);
            let dipole = parts::part_qty::<MagneticDipoleMoment>(
                ctx,
                p,
                "max_dipole",
                "Magnetorquer values",
                &mut m,
            );
            let units = units?;
            Some(UnloadTimeMtq {
                id: p.id.clone(),
                axis: axis?,
                max_dipole: times(dipole?, units),
            })
        })
        .collect();
    let field_sampling = timeline::sampling_of(ctx, SamplingSpan::OrbitAverage, &mut m);
    let all_thrusters = thrust::thrusters(ctx, mode, &mut m);
    let thrusters = thrust::combined(ctx, mode, &all_thrusters, &mut m);
    // 値の取得に失敗したことは、使う手段が無いことではない（不足入力は別に載っている）
    let none_in_use = !mtq_in_use && !thrust::any_in_use(ctx, mode);
    let any_thruster = by_role(ctx, Role::Thruster).next().is_some();
    require_unloading_means(none_in_use, any_mtq || any_thruster, &mut m);
    let center_of_mass = if thrusters.is_empty() {
        None
    } else {
        mass_geometry::mass_and_center(ctx, &mut m).map(|(_, center)| center)
    };
    m.finish(|| {
        Some(UnloadTimeInput {
            momentum: None,
            wheels,
            usable_momentum_fraction: usable_momentum_fraction(ctx),
            momentum_direction: None,
            magnetorquers: mtq,
            field: Some(UnloadTimeField::Orbit {
                sampling: field_sampling?,
            }),
            mtq_efficiency: settings(ctx)
                .and_then(|s| s.unload_dipole_fraction)
                .map(Fraction::new),
            thrusters,
            center_of_mass,
            required_time: None,
        })
    })
}

/// `aocs.sensor_fov`: 視線（boresight）を持つセンサ。
pub fn sensor_fov(ctx: &Context<'_>) -> Result<SensorFovInput, MissingInputs> {
    sensor_fov_for_mode(ctx, timeline::case_mode_id(ctx).as_deref())
}

/// 天体ごとの侵入の上限（`intrusion:<センサ>:<天体>` の `at_most` の要求）。
fn intrusion_limits(ctx: &Context<'_>, sensor: &str) -> Vec<SensorFovTargetLimit> {
    SensorFovTarget::ALL
        .into_iter()
        .filter_map(|target| {
            let key = sat_checkkey::sensor_target_intrusion(sensor, target.key());
            let c = ctx.criterion("aocs.sensor_fov", &key)?;
            Some(SensorFovTargetLimit {
                target,
                max_fraction: Fraction::new(c.si),
            })
        })
        .collect()
}

/// 明示したモードの姿勢則で視野を評価する入力。センサの選択は通常の解析と同じ。
pub fn sensor_fov_for_mode(
    ctx: &Context<'_>,
    mode: Option<&str>,
) -> Result<SensorFovInput, MissingInputs> {
    let ctx = &ctx.with_joint_mode(mode);
    let mut m = MissingInputs::new();
    let t = timeline::timeline_over(ctx, mode, SamplingSpan::OrbitAverage, &mut m);
    // 書かれているのに読めない視野・禁止角は、無いこと（禁止角なし）にせず不足入力にする
    let angle = |p: &fune_model::resolve::ResolvedPart, a: &str, m: &mut MissingInputs| {
        ctx.scalar_written::<Angle>(p, a, "Sensor field of view or exclusion angle", m)
            .map(Qty::<Angle>::from_raw)
    };
    let sensors: Vec<SensorFovSensor> = ctx
        .parts_with(SENSOR_ROLES, &[])
        .into_iter()
        .filter_map(|p| {
            // 視線が無くても角度は読む（読めない角度をまとめて報告するため）
            let boresight = direction_body(
                ctx,
                p,
                "boresight",
                "Boresight direction (part frame)",
                &mut m,
            );
            let [
                fov_half_angle,
                exclusion_sun,
                exclusion_earth,
                exclusion_moon,
            ] = [
                "fov_half_angle",
                "exclusion_sun",
                "exclusion_earth",
                "exclusion_moon",
            ]
            .map(|a| angle(p, a, &mut m));
            Some(SensorFovSensor {
                id: p.id.clone(),
                boresight: boresight?,
                fov_half_angle,
                exclusion_sun,
                exclusion_earth,
                exclusion_moon,
                max_intrusion_fraction: ctx
                    .criterion("aocs.sensor_fov", &sat_checkkey::sensor_intrusion(&p.id))
                    .map(|c| Fraction::new(c.si)),
                max_intrusion_by_target: intrusion_limits(ctx, &p.id),
            })
        })
        .collect();
    if sensors.is_empty() {
        m.push(
            Target::any_of_roles(SENSOR_ROLES, Some("boresight")),
            "No sensor with a boresight (role = star_tracker / sun_sensor / camera)",
        );
    }
    let ids = sensors.iter().map(|s| s.id.as_str()).collect();
    let joints = crate::pose::joints_of(ctx, ids, &mut m);
    m.finish(|| {
        Some(SensorFovInput {
            timeline: t?,
            sensors,
            joints,
        })
    })
}

/// `aocs.slew_time`: 設定の角度（`slew_angle`）を、機体の x・y・z の最悪の軸まわりに回る時間。慣性は質量特性から（関節があれば可動範囲での最悪値）。
pub fn slew_time(ctx: &Context<'_>) -> Result<SlewTimeInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let wheels = wheels(ctx, &mut m);
    let attitude = mass_geometry::attitude(ctx, &mut m);
    let s = settings(ctx);
    let angle = setting(
        &dims::AOCS_SLEW_ANGLE,
        &[],
        s.and_then(|s| s.slew_angle.as_ref()),
        "Slew angle",
        &mut m,
    );
    // 姿勢変更の時間の上限は要求が持つ（`aocs.slew_time` の `slew_time`）。無ければ判定しない
    let required_time = ctx
        .criterion("aocs.slew_time", "slew_time")
        .map(|c| Qty::<Time>::from_raw(c.si));
    m.finish(|| {
        let (_, basis) = attitude?;
        Some(SlewTimeInput {
            // 関節があれば、機体の軸ごとの可動範囲での最大の慣性（遅くなる側）
            inertia: basis.slew_inertia,
            wheels,
            usable_momentum_fraction: usable_momentum_fraction(ctx),
            angle: angle?,
            axis: None,
            required_time,
            joint_notes: basis.notes,
        })
    })
}
