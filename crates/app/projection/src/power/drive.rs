//! `power.joint_drive`: 関節を持つ部品（`[joint]`）と、その部品の状態ごとの消費電力・総回転数の定格（`rated_revolutions`）、
//! 姿勢則を持つモードごとの軌道の時系列と関節の則、モードの状態の割り当て。

use super::base_mode;
use crate::context::Context;
use crate::missing::MissingInputs;
use crate::parts::{POWER_REASON, has_value, state_values_written};
use crate::{pose, timeline};
use fune_model::Target;
use fune_model::design::AnalysisSystem;
use sat_analysis::joint::ThermalJoint;
use sat_analysis::modes::ModeDef;
use sat_analysis::power::joint_drive::{JointDriveCase, JointDriveInput, JointDrivePart};
use sat_analysis::spec::SamplingSpan;
use sat_units::typed::{Dimensionless, Power, Qty};
use std::collections::BTreeSet;

/// 関節を持つ部品が無ければ不足の入力。ミッション期間は無くてもよい（総回転数を出さない）。
pub fn joint_drive(ctx: &Context<'_>) -> Result<JointDriveInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let written = ctx.with_joint_mode(None);
    let jointed: BTreeSet<&str> = ctx
        .parts()
        .filter(|p| p.joint.is_some())
        .map(|p| p.id.as_str())
        .collect();
    if jointed.is_empty() {
        m.push(
            Target::any_part("joint"),
            "No part with a joint ([joint]); add one with `fune part joint <ID>`",
        );
    }
    let drives = drives(ctx, &jointed, &mut m);
    let modes = assignments(ctx, &jointed);
    let joints = pose::joints_of(&written, jointed, &mut m);
    let cases = cases(ctx, &joints, &mut m);
    m.finish(|| {
        Some(JointDriveInput {
            joints,
            drives,
            cases,
            modes,
            base_mode: base_mode(ctx),
            mission_duration: ctx.mission_duration(),
        })
    })
}

fn drives(
    ctx: &Context<'_>,
    jointed: &BTreeSet<&str>,
    m: &mut MissingInputs,
) -> Vec<JointDrivePart> {
    ctx.parts()
        .filter(|p| jointed.contains(p.id.as_str()))
        .map(|p| JointDrivePart {
            id: p.id.clone(),
            power: has_value(p, "power")
                .then(|| state_values_written::<Power>(ctx, p, "power", POWER_REASON, m))
                .flatten(),
            rated_revolutions: ctx
                .scalar_written::<Dimensionless>(
                    p,
                    "rated_revolutions",
                    "Rated turns of the joint over its life",
                    m,
                )
                .map(Qty::from_raw),
        })
        .collect()
}

/// 関節を持つ部品だけの状態の割り当て（ほかの部品の割り当ては使わない）。
fn assignments(ctx: &Context<'_>, jointed: &BTreeSet<&str>) -> Vec<ModeDef> {
    let mut modes = ctx.modes();
    for mode in &mut modes {
        mode.assignments
            .retain(|a| jointed.contains(a.part.as_str()));
        mode.eclipse.retain(|a| jointed.contains(a.part.as_str()));
    }
    modes
}

fn cases(ctx: &Context<'_>, joints: &[ThermalJoint], m: &mut MissingInputs) -> Vec<JointDriveCase> {
    let modes = timeline::modes_with_law(ctx);
    if modes.is_empty() {
        m.push(
            AnalysisSystem::Aocs.setting_path().child(&["law"]),
            "Attitude law (per mode)",
        );
    }
    let mut out = Vec::new();
    for mode in modes {
        let laws = joints.iter().map(|j| (&j.id, &j.law));
        let joint_laws = pose::joint_laws_in(ctx, Some(&mode), laws, m);
        if let Some(timeline) =
            timeline::timeline_over(ctx, Some(&mode), SamplingSpan::OrbitAverage, m)
        {
            out.push(JointDriveCase {
                mode,
                timeline,
                joint_laws,
            });
        }
    }
    out
}
