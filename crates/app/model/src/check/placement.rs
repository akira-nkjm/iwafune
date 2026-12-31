//! 部品の置き場所の検査: 取付先・取付点・循環と、書かれた姿勢。`fune check` の全体と、書き出しが置き場所の誤りを並べるときの
//! [`placement`] が共有する。

use super::Ctx;
use crate::chain::chain;
use crate::design::{Configuration, Design, EntityKey, Part, Pose, position_unit};
use crate::diagnostic::Diagnostic;
use crate::target::Target;
use crate::value::units::{expect_dimension, to_si};

/// 部品 `part` の置き場所を決めるもののうち、解決が代わりの値（0・恒等・取付先なし）に置き換えた書き方の診断: 自分の取付先・取付点・循環、
/// 自分を付ける取付点の姿勢、形態 `configuration`（`None` は基準）で有効な自分の姿勢。取付先の部品の分は、その部品で見る。
pub fn placement(design: &Design, part: &Part, configuration: Option<&str>) -> Vec<Diagnostic> {
    let mut ctx = Ctx {
        design,
        out: Vec::new(),
    };
    let entity = EntityKey::Part(part.id.to_string());
    check_mount_target(&mut ctx, part, &entity);
    if let Some(mount) = &part.mount
        && let Some(point) = &mount.point
        && let Some(parent) = design.parts.get(mount.on.as_str())
        && let Some(pose) = parent.mount_points.get(point)
    {
        check_mount_point(&mut ctx, parent, point, pose);
    }
    let row = configuration
        .and_then(|c| design.configurations.get(c))
        .filter(|c| c.pose.contains_key(part.id.as_str()));
    if let Some(pose) = design.pose_in(part, configuration) {
        match row {
            Some(c) => check_configuration_pose(&mut ctx, c, part.id.as_str(), pose),
            None => check_part_pose(&mut ctx, part, pose),
        }
    }
    ctx.out
}

/// 部品の `[pose]`。
pub(super) fn check_part_pose(ctx: &mut Ctx, part: &Part, pose: &Pose) {
    let entity = EntityKey::Part(part.id.to_string());
    let target = Target::pose(part.id.as_str(), None);
    check_pose(ctx, &entity, &["pose"], &target, pose);
}

/// 部品 `part` の取付点 `name` の姿勢。
pub(super) fn check_mount_point(ctx: &mut Ctx, part: &Part, name: &str, pose: &Pose) {
    let entity = EntityKey::Part(part.id.to_string());
    let target = Target::pose(part.id.as_str(), Some(name));
    check_pose(ctx, &entity, &["mount_points", name], &target, pose);
}

/// 形態の `[pose.<部品>]`。
pub(super) fn check_configuration_pose(
    ctx: &mut Ctx,
    configuration: &Configuration,
    part: &str,
    pose: &Pose,
) {
    let entity = EntityKey::Configuration(configuration.id.to_string());
    let target = Target::configuration(configuration.id.as_str(), Some(&format!("pose.{part}")));
    check_pose(ctx, &entity, &["pose", part], &target, pose);
}

/// 取付先・取付点・循環。
pub(super) fn check_mount_target(ctx: &mut Ctx, part: &Part, entity: &EntityKey) {
    let design = ctx.design;
    let Some(mount) = &part.mount else {
        return;
    };
    let target = Some(Target::Mount {
        part: part.id.to_string(),
    });
    let Some(parent) = design.parts.get(mount.on.as_str()) else {
        return ctx.error(
            "ref.mount",
            entity,
            &["mount", "on"],
            target,
            format!("Mount target part `{}` is not defined", mount.on),
        );
    };
    if let Some(point) = &mount.point
        && !parent.mount_points.contains_key(point)
    {
        ctx.error(
            "ref.mount_point",
            entity,
            &["mount", "point"],
            target.clone(),
            format!("Part `{}` has no mount point `{point}`", mount.on),
        );
    }
    if mount_cycle(design, part) {
        ctx.error(
            "mount.cycle",
            entity,
            &["mount"],
            target,
            "The mount chain is circular",
        );
    }
}

fn mount_cycle(design: &Design, part: &Part) -> bool {
    let mut parts = chain(
        Some(part),
        |p: &&Part| p.id.as_str(),
        |p| {
            p.mount
                .as_ref()
                .and_then(|m| design.parts.get(m.on.as_str()))
        },
    );
    parts.by_ref().for_each(drop);
    parts.cycled()
}

/// 姿勢 1 つ（部品の `pose`・取付点の姿勢・形態の `[pose.<部品>]`）。`keys` は診断の位置（ファイルの中のキーの列）、
/// `target` は診断の対象。**姿勢の検査はここだけ**（形態の検査も使う）。
fn check_pose(ctx: &mut Ctx, entity: &EntityKey, keys: &[&str], target: &Target, pose: &Pose) {
    let target = || Some(target.clone());
    if let Some(p) = &pose.position {
        let unit = position_unit(p);
        if let Err(e) = expect_dimension(unit, "Length") {
            let code = match e {
                crate::value::ValueError::Dimension { .. } => "unit.dimension",
                _ => "unit.parse",
            };
            ctx.error(code, entity, keys, target(), e.to_string());
        } else if [p.x, p.y, p.z]
            .iter()
            .any(|v| !to_si(*v, unit).is_ok_and(f64::is_finite))
        {
            let message = "Every component of the position must be a finite number";
            ctx.error("vector.not_finite", entity, keys, target(), message);
        }
    }
    if let Some(q) = &pose.orientation {
        let norm = (q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z).sqrt();
        if !norm.is_finite() || (norm - 1.0).abs() > super::UNIT_NORM_TOLERANCE {
            ctx.error(
                "pose.quaternion_norm",
                entity,
                keys,
                target(),
                format!("The attitude quaternion does not have norm 1 ({norm:.4})"),
            );
        }
    }
}
