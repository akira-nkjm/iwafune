//! 部品の関節（`[joint]`）の検査。軸と向ける方向は零でない無次元の方向、太陽追尾は `track` が要り軸と平行でない、
//! 角度と範囲は角度の単位で `min < max`、一定の角度は範囲の中、角速度の上限は角速度の単位で正。関節を持つ部品には情報 `joint.scope` を 1 つ出す
//! （電源の入射と影と熱の外部入熱は角度を、質量特性は可動範囲を使い、姿勢の解析は可動範囲の最悪値を使い、書かれた姿勢を使う解析を知らせます）。

use super::Ctx;
use crate::design::{EntityKey, Joint, JointLaw, JointOverride, Part};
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

/// 関節を持つ部品と、形態とモードの則の上書きの検査。
pub(super) fn check_joints(ctx: &mut Ctx) {
    let design = ctx.design;
    for part in design.parts.values() {
        if let Some(joint) = &part.joint {
            check_joint(ctx, part, joint);
        }
    }
    check_overrides(ctx);
}

/// 則の書かれた場所: ファイルのエンティティ、則の表までのキー、診断の対象。
struct At<'a> {
    entity: EntityKey,
    keys: Vec<&'a str>,
    target: Target,
}

impl<'a> At<'a> {
    /// 表の中のキー `key` までのキーの列。
    fn key(&self, key: &'a str) -> Vec<&'a str> {
        let mut keys = self.keys.clone();
        keys.push(key);
        keys
    }
}

/// 形態とモードの `[joint.<部品>]`: キーは関節を持つ部品で、則は部品の軸と範囲に対して部品の則と同じ検査を通る。
/// 部品の軸と範囲そのものの誤りは部品の検査が報告するので、ここでは重ねない。
fn check_overrides(ctx: &mut Ctx) {
    let design = ctx.design;
    for mode in design.modes.values() {
        for (part, over) in &mode.joint {
            let at = At {
                entity: EntityKey::Mode(mode.id.to_string()),
                keys: vec!["joint", part.as_str()],
                target: Target::mode(mode.id.as_str(), Some(part.as_str())),
            };
            check_override(ctx, &at, part.as_str(), over);
        }
    }
    for c in design.configurations.values() {
        for (part, over) in &c.joint {
            let at = At {
                entity: EntityKey::Configuration(c.id.to_string()),
                keys: vec!["joint", part.as_str()],
                target: Target::configuration(c.id.as_str(), Some(&format!("joint.{part}"))),
            };
            check_override(ctx, &at, part.as_str(), over);
        }
    }
}

fn check_override(ctx: &mut Ctx, at: &At, part: &str, over: &JointOverride) {
    let Some(p) = ctx.design.parts.get(part) else {
        let message = format!("Part `{part}` is not defined");
        ctx.error(
            "ref.part",
            &at.entity,
            &at.keys,
            Some(at.target.clone()),
            message,
        );
        return;
    };
    let Some(joint) = &p.joint else {
        let message = format!(
            "Part `{part}` has no [joint], so there is no joint law to override. Give the part a joint first (`fune part joint`)"
        );
        ctx.error(
            "joint.override",
            &at.entity,
            &at.keys,
            Some(at.target.clone()),
            message,
        );
        return;
    };
    let axis = &joint.axis;
    let axis = unit_vector([axis.x, axis.y, axis.z]);
    let range = joint.range.as_ref().and_then(|r| {
        let unit = expect_dimension(&r.unit, "Angle").ok()?;
        (r.min < r.max).then(|| [unit.to_si(r.min), unit.to_si(r.max)])
    });
    check_law(ctx, at, &joint.with_override(over), axis, range);
}

/// 長さ 1 に直した向き（零か有限でなければ `None`）。
fn unit_vector(v: [f64; 3]) -> Option<[f64; 3]> {
    let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    (norm.is_finite() && norm > 0.0).then(|| v.map(|x| x / norm))
}

fn check_joint(ctx: &mut Ctx, part: &Part, joint: &Joint) {
    let at = At {
        entity: EntityKey::Part(part.id.to_string()),
        keys: vec!["joint"],
        target: Target::Part {
            id: part.id.to_string(),
        },
    };
    let axis = direction(ctx, &at, "axis", &joint.axis);
    let range = joint.range.as_ref().and_then(|r| check_range(ctx, &at, r));
    if let Some(rate) = &joint.max_rate {
        check_max_rate(ctx, &at, rate);
    }
    check_law(ctx, &at, joint, axis, range);
    ctx.info(
        "joint.scope",
        &at.entity,
        &at.keys,
        Some(at.target.clone()),
        format!(
            "Part `{}` has a joint. Power follows its angle for solar incidence and part shadows, and the thermal external inputs \
             (direct solar, albedo, planetary infrared, the direct-solar shadows between parts, and the covered and facing faces with the \
             emission to space) follow it too. Mass properties \
             apply the angle of a `fixed` joint and report the range over the travel of a tracking one, and the attitude analyses (slew time, reaction wheel unloading frequency, \
             disturbance torques) take the worst case over that range. The unloading frequency also counts the momentum and the reaction torque of the parts a tracking joint turns. The areas and centres of pressure of the aerodynamic and \
             solar-pressure torques follow the angle at each time. The drag area taken from the part boxes is averaged over that range. The sensor field of view turns the boresight of the \
             sensors it carries to the angle at each time. Interference and cone clearance sweep the same range \
             and report parts that overlap, or enter a sensor, antenna or plume cone, at some angle (each joint alone, and the joints a pair depends on moved together; \
             a contact that exists only between two samples can be missed by the step limit the result states). Thermal \
             internal view factors follow the angle too, while enclosure radiation (the box model), conduction and the placement in the 3-D view use the \
             written pose (the Layout page can show other angles without changing the design), and RCS unloading keeps a tracking joint at the written pose. \
             The geometry export applies the angle of a `fixed` joint and keeps a tracking joint at the written pose. \
             A link whose antenna a `station_tracking` joint turns takes its pointing loss from the error the joint leaves, unless the link writes `pointing_loss`. The power and heat of the drive are those of the part's state `driving` in each mode",
            part.id
        ),
    );
}

/// 則（`law`・`track`・`angle`）の検査。部品の `[joint]` と、形態とモードの上書きで共通。
fn check_law(
    ctx: &mut Ctx,
    at: &At,
    joint: &Joint,
    axis: Option<[f64; 3]>,
    range: Option<[f64; 2]>,
) {
    let track = joint
        .track
        .as_ref()
        .and_then(|t| direction(ctx, at, "track", t));
    if joint.law.is_tracking() {
        check_tracking(ctx, at, joint, axis, track);
    } else if joint.track.is_some() {
        unused(ctx, at, "track", joint.law.as_str());
    }
    if joint.law == JointLaw::StationTracking && ctx.design.conditions.ground.is_empty() {
        ctx.warning(
            "joint.station_missing",
            &at.entity,
            &at.key("law"),
            Some(at.target.clone()),
            "A station_tracking joint needs a ground station (conditions/ground/<id>.toml)",
        );
    }
    if let Some(angle) = &joint.angle {
        if joint.law.is_tracking() {
            unused(ctx, at, "angle", joint.law.as_str());
        }
        check_angle(ctx, at, angle, range);
    } else if joint.law == JointLaw::Fixed {
        // 角度を省略した固定則の実効角度（解析は範囲の外ならエラーにする）
        let default = crate::value::Quantity::new(crate::resolve::DEFAULT_ANGLE_RAD, "rad");
        check_angle(ctx, at, &default, range);
    }
}

/// 方向（軸・向ける方向）: 無次元（単位・座標系を書かない）、有限、零でない。単位ベクトルに直した値を返す。
fn direction(ctx: &mut Ctx, at: &At, key: &str, v: &Vector3) -> Option<[f64; 3]> {
    let keys = at.key(key);
    if v.unit.is_some() || v.frame.is_some() {
        ctx.error(
            "joint.direction",
            &at.entity,
            &keys,
            Some(at.target.clone()),
            format!("The joint {key} is a direction in the part frame: write x, y and z only (no unit or frame)"),
        );
        return None;
    }
    let unit = unit_vector([v.x, v.y, v.z]);
    if unit.is_none() {
        let code = if key == "axis" {
            "joint.axis_zero"
        } else {
            "joint.track_zero"
        };
        ctx.error(
            code,
            &at.entity,
            &keys,
            Some(at.target.clone()),
            format!("The joint {key} must be a non-zero vector"),
        );
    }
    unit
}

/// 追尾の則: `track` が要り、軸と平行でない。
fn check_tracking(
    ctx: &mut Ctx,
    at: &At,
    joint: &Joint,
    axis: Option<[f64; 3]>,
    track: Option<[f64; 3]>,
) {
    if joint.track.is_none() {
        ctx.error(
            "joint.track_missing",
            &at.entity,
            &at.key("law"),
            Some(at.target.clone()),
            format!(
                "A {} joint needs `track`, the part-frame direction to turn toward {}",
                joint.law.as_str(),
                aimed_at(joint.law)
            ),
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
            &at.entity,
            &at.key("track"),
            Some(at.target.clone()),
            format!(
                "The joint `track` is parallel to its axis, so turning about the axis cannot move it toward {}",
                aimed_at(joint.law)
            ),
        );
    }
}

/// 追尾の則が `track` を向ける相手。
fn aimed_at(law: JointLaw) -> &'static str {
    match law {
        JointLaw::StationTracking => "the ground station",
        JointLaw::SunTracking | JointLaw::Fixed => "the Sun",
    }
}

/// 使わない欄（`law` に対して）。
fn unused(ctx: &mut Ctx, at: &At, key: &str, law: &str) {
    ctx.warning(
        "joint.unused",
        &at.entity,
        &at.key(key),
        Some(at.target.clone()),
        format!("The joint `{key}` is not used by law `{law}`"),
    );
}

/// 範囲: 角度の単位、有限、`min < max`。SI（rad）の `[min, max]` を返す。
fn check_range(ctx: &mut Ctx, at: &At, range: &crate::value::RangeValue) -> Option<[f64; 2]> {
    let keys = at.key("range");
    let unit = match expect_dimension(&range.unit, "Angle") {
        Ok(u) => u,
        Err(e) => {
            ctx.error(
                unit_code(&e),
                &at.entity,
                &keys,
                Some(at.target.clone()),
                e.to_string(),
            );
            return None;
        }
    };
    if !(range.min.is_finite() && range.max.is_finite()) || range.min >= range.max {
        ctx.error(
            "joint.range",
            &at.entity,
            &keys,
            Some(at.target.clone()),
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
            &at.entity,
            &keys,
            Some(at.target.clone()),
            format!(
                "The joint range is wider than four turns (min {}, max {} {}): a joint travel does not span that much, check the angle unit",
                range.min, range.max, range.unit
            ),
        );
        return None;
    }
    Some(si)
}

/// 駆動の角速度の上限: 角速度の単位、正の有限の値。
fn check_max_rate(ctx: &mut Ctx, at: &At, rate: &crate::value::Quantity) {
    let (code, message) = match expect_dimension(&rate.unit, "AngularVelocity") {
        Err(e) => (unit_code(&e), e.to_string()),
        Ok(u) if !(u.to_si(rate.value).is_finite() && u.to_si(rate.value) > 0.0) => (
            "joint.max_rate",
            format!(
                "The joint max_rate must be a positive number ({} {}). Leave it out for a joint that always keeps up",
                rate.value, rate.unit
            ),
        ),
        Ok(_) => return,
    };
    ctx.error(
        code,
        &at.entity,
        &at.key("max_rate"),
        Some(at.target.clone()),
        message,
    );
}

/// 一定の角度: 角度の単位、有限、範囲の中。
fn check_angle(ctx: &mut Ctx, at: &At, angle: &crate::value::Quantity, range: Option<[f64; 2]>) {
    let keys = at.key("angle");
    let unit = match expect_dimension(&angle.unit, "Angle") {
        Ok(u) => u,
        Err(e) => {
            ctx.error(
                unit_code(&e),
                &at.entity,
                &keys,
                Some(at.target.clone()),
                e.to_string(),
            );
            return;
        }
    };
    if !angle.value.is_finite() {
        ctx.error(
            "joint.angle",
            &at.entity,
            &keys,
            Some(at.target.clone()),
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
            &at.entity,
            &keys,
            Some(at.target.clone()),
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
