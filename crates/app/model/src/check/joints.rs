//! 部品の関節（`[joint]`）の検査。軸と向ける方向は零でない無次元の方向、太陽追尾は `track` が要り軸と平行でない、
//! 角度と範囲は角度の単位で `min < max`、一定の角度は範囲の中。関節を持つ部品には情報 `joint.scope` を 1 つ出す
//! （電源の入射と影と熱の外部入熱は角度を、質量特性は可動範囲を使い、姿勢の解析は可動範囲の最悪値を使い、書かれた姿勢を使う解析を知らせます）。

use super::Ctx;
use crate::design::{EntityKey, Joint, JointLaw, Part};
use crate::target::Target;
use crate::value::Vector3;
use crate::value::units::expect_dimension;

/// `track` が軸と平行とみなす、2 本の単位ベクトルの外積の大きさ（sin）。解析が角度を決められない境目
/// （`sat_astro::math::joint::PROJECTION_EPSILON`）より大きい（projection のテストが確かめる）ので、
/// この検査を通った `track` は解析で角度が決まらないことがない。
pub const JOINT_TRACK_PARALLEL_SIN: f64 = 1e-6;

/// 範囲の幅の上限 [rad]（4 周 = 8π）。回転の関節で 1 周を超える範囲は意味がなく、数周を超えるのは単位の取り違えでしか起きない。
/// 解析の走査が受け付ける幅（`sat_analysis::structure::joint_range::MAX_TRAVEL`）と同じ値（projection のテストが一致を確かめる）。
pub const JOINT_RANGE_MAX_WIDTH_RAD: f64 = 8.0 * std::f64::consts::PI;

/// 関節を持つ部品の検査。
pub(super) fn check_joints(ctx: &mut Ctx) {
    let design = ctx.design;
    for part in design.parts.values() {
        if let Some(joint) = &part.joint {
            check_joint(ctx, part, joint);
        }
    }
}

fn check_joint(ctx: &mut Ctx, part: &Part, joint: &Joint) {
    let entity = EntityKey::Part(part.id.to_string());
    let target = || {
        Some(Target::Part {
            id: part.id.to_string(),
        })
    };
    let axis = direction(ctx, &entity, &target, "axis", &joint.axis);
    let track = joint
        .track
        .as_ref()
        .and_then(|t| direction(ctx, &entity, &target, "track", t));
    match joint.law {
        JointLaw::SunTracking => {
            check_tracking(ctx, &entity, &target, joint, axis, track);
        }
        JointLaw::Fixed => {
            if joint.track.is_some() {
                unused(ctx, &entity, &target, "track", "fixed");
            }
        }
    }
    let range = joint
        .range
        .as_ref()
        .and_then(|r| check_range(ctx, &entity, &target, r));
    if let Some(angle) = &joint.angle {
        if joint.law == JointLaw::SunTracking {
            unused(ctx, &entity, &target, "angle", "sun_tracking");
        }
        check_angle(ctx, &entity, &target, angle, range);
    } else if joint.law == JointLaw::Fixed {
        // 角度を省略した固定則の実効角度（解析は範囲の外ならエラーにする）
        let default = crate::value::Quantity::new(crate::resolve::DEFAULT_ANGLE_RAD, "rad");
        check_angle(ctx, &entity, &target, &default, range);
    }
    ctx.info(
        "joint.scope",
        &entity,
        &["joint"],
        target(),
        format!(
            "Part `{}` has a joint. Power follows its angle for solar incidence and part shadows, and the thermal external inputs \
             (direct solar, albedo, planetary infrared, the direct-solar shadows between parts, and the covered and facing faces with the \
             emission to space) follow it too. Mass properties \
             apply the angle of a `fixed` joint and report the range over the travel of a tracking one, and the attitude analyses (slew time, reaction wheel unloading frequency, \
             disturbance torques) take the worst case over that range. The sensor field of view turns the boresight of the \
             sensors it carries to the angle at each time. Interference and cone clearance sweep the same range \
             and report parts that overlap, or enter a sensor, antenna or plume cone, at some angle (each joint on its own; \
             a contact that exists only between two samples can be missed by the step limit the result states). Thermal \
             internal view factors, enclosure radiation, conduction, the thermal image and the 3-D view use the \
             written pose, and RCS unloading keeps a tracking joint at the written pose. The geometry export applies the angle of a \
             `fixed` joint and keeps a tracking joint at the written pose",
            part.id
        ),
    );
}

/// 方向（軸・向ける方向）: 無次元（単位・座標系を書かない）、有限、零でない。単位ベクトルに直した値を返す。
fn direction(
    ctx: &mut Ctx,
    entity: &EntityKey,
    target: &dyn Fn() -> Option<Target>,
    key: &str,
    v: &Vector3,
) -> Option<[f64; 3]> {
    let keys = ["joint", key];
    if v.unit.is_some() || v.frame.is_some() {
        ctx.error(
            "joint.direction",
            entity,
            &keys,
            target(),
            format!("The joint {key} is a direction in the part frame: write x, y and z only (no unit or frame)"),
        );
        return None;
    }
    let norm = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    if !(norm.is_finite() && norm > 0.0) {
        let code = if key == "axis" {
            "joint.axis_zero"
        } else {
            "joint.track_zero"
        };
        ctx.error(
            code,
            entity,
            &keys,
            target(),
            format!("The joint {key} must be a non-zero vector"),
        );
        return None;
    }
    Some([v.x / norm, v.y / norm, v.z / norm])
}

/// 太陽追尾: `track` が要り、軸と平行でない。
fn check_tracking(
    ctx: &mut Ctx,
    entity: &EntityKey,
    target: &dyn Fn() -> Option<Target>,
    joint: &Joint,
    axis: Option<[f64; 3]>,
    track: Option<[f64; 3]>,
) {
    if joint.track.is_none() {
        ctx.error(
            "joint.track_missing",
            entity,
            &["joint", "law"],
            target(),
            "A sun_tracking joint needs `track`, the part-frame direction to turn toward the Sun",
        );
        return;
    }
    let (Some(a), Some(t)) = (axis, track) else {
        return;
    };
    let cross = [
        a[1] * t[2] - a[2] * t[1],
        a[2] * t[0] - a[0] * t[2],
        a[0] * t[1] - a[1] * t[0],
    ];
    let sin = cross.iter().map(|c| c * c).sum::<f64>().sqrt();
    if sin < JOINT_TRACK_PARALLEL_SIN {
        ctx.error(
            "joint.track_parallel",
            entity,
            &["joint", "track"],
            target(),
            "The joint `track` is parallel to its axis, so turning about the axis cannot move it toward the Sun",
        );
    }
}

/// 使わない欄（`law` に対して）。
fn unused(
    ctx: &mut Ctx,
    entity: &EntityKey,
    target: &dyn Fn() -> Option<Target>,
    key: &str,
    law: &str,
) {
    ctx.warning(
        "joint.unused",
        entity,
        &["joint", key],
        target(),
        format!("The joint `{key}` is not used by law `{law}`"),
    );
}

/// 範囲: 角度の単位、有限、`min < max`。SI（rad）の `[min, max]` を返す。
fn check_range(
    ctx: &mut Ctx,
    entity: &EntityKey,
    target: &dyn Fn() -> Option<Target>,
    range: &crate::value::RangeValue,
) -> Option<[f64; 2]> {
    let keys = ["joint", "range"];
    let unit = match expect_dimension(&range.unit, "Angle") {
        Ok(u) => u,
        Err(e) => {
            ctx.error(unit_code(&e), entity, &keys, target(), e.to_string());
            return None;
        }
    };
    if !(range.min.is_finite() && range.max.is_finite()) || range.min >= range.max {
        ctx.error(
            "joint.range",
            entity,
            &keys,
            target(),
            format!(
                "The joint range needs min < max (min {}, max {})",
                range.min, range.max
            ),
        );
        return None;
    }
    let si = [unit.to_si(range.min), unit.to_si(range.max)];
    if si[1] - si[0] > JOINT_RANGE_MAX_WIDTH_RAD {
        ctx.error(
            "joint.range",
            entity,
            &keys,
            target(),
            format!(
                "The joint range is wider than four turns (min {}, max {} {}): a joint travel does not span that much, check the angle unit",
                range.min, range.max, range.unit
            ),
        );
        return None;
    }
    Some(si)
}

/// 一定の角度: 角度の単位、有限、範囲の中。
fn check_angle(
    ctx: &mut Ctx,
    entity: &EntityKey,
    target: &dyn Fn() -> Option<Target>,
    angle: &crate::value::Quantity,
    range: Option<[f64; 2]>,
) {
    let keys = ["joint", "angle"];
    let unit = match expect_dimension(&angle.unit, "Angle") {
        Ok(u) => u,
        Err(e) => {
            ctx.error(unit_code(&e), entity, &keys, target(), e.to_string());
            return;
        }
    };
    if !angle.value.is_finite() {
        ctx.error(
            "joint.angle",
            entity,
            &keys,
            target(),
            "The joint angle must be a finite number",
        );
        return;
    }
    let rad = unit.to_si(angle.value);
    // 解析（`SolarJointLaw::validate`）と同じく許容差なしで比べる
    if let Some([min, max]) = range
        && (rad < min || rad > max)
    {
        ctx.error(
            "joint.angle_range",
            entity,
            &keys,
            target(),
            format!(
                "The joint angle {} {} is outside its range",
                angle.value, angle.unit
            ),
        );
    }
}

/// 単位の誤りの診断コード（姿勢の検査と同じ）。
fn unit_code(e: &crate::value::ValueError) -> &'static str {
    match e {
        crate::value::ValueError::Dimension { .. } => "unit.dimension",
        _ => "unit.parse",
    }
}
