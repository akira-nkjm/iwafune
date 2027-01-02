//! 姿勢の解析が関節の可動範囲の値を使ったことの判定文（情報）。使った量・関節・角度・書かれた姿勢の値を言う。

use super::{AttitudeJointNotes, EnvelopeQuantity, EnvelopeUse};
use crate::spec::{Check, Verdict, quantity_text};
use crate::structure::external_geometry::BodyAxis;
use crate::structure::joint_range::combination_step_text;
use sat_units::typed::{Angle, Length, MomentOfInertia};

fn axis_name(axis: Option<BodyAxis>) -> &'static str {
    match axis {
        Some(BodyAxis::X) => "x",
        Some(BodyAxis::Y) => "y",
        Some(BodyAxis::Z) => "z",
        None => "",
    }
}

/// 使った値 1 つの文（`about x: 3.705 kg·m² at joint `drive` angle 90° (written pose 0.0883 kg·m²)`）。
fn use_text(u: &EnvelopeUse) -> String {
    let (worst, written) = match u.quantity {
        EnvelopeQuantity::Inertia | EnvelopeQuantity::PrincipalSpread => (
            quantity_text::<MomentOfInertia>(u.worst),
            quantity_text::<MomentOfInertia>(u.written),
        ),
        EnvelopeQuantity::CentreOfMassMin | EnvelopeQuantity::CentreOfMassMax => (
            quantity_text::<Length>(u.worst),
            quantity_text::<Length>(u.written),
        ),
    };
    let others: String = u
        .with
        .iter()
        .map(|j| {
            format!(
                " with joint `{}` at {}",
                j.joint,
                quantity_text::<Angle>(j.angle.value())
            )
        })
        .collect();
    format!(
        "{} (joint `{}` at {}{}; written pose {})",
        worst,
        u.joint,
        quantity_text::<Angle>(u.angle.value()),
        others,
        written
    )
}

fn list(uses: &[&EnvelopeUse], head: impl Fn(&EnvelopeUse) -> String) -> String {
    uses.iter()
        .map(|u| format!("{} {}", head(u), use_text(u)))
        .collect::<Vec<_>>()
        .join("; ")
}

fn combined(notes: &AttitudeJointNotes) -> Option<Check> {
    let step = notes.combined_step?.value();
    Some(Check::new(
        "joint_envelope_combined",
        "Joints combined",
        Verdict::Ok,
        format!(
            "The values are the worst with {} joints moved together. {}",
            notes.swept_joints,
            combination_step_text(step)
        ),
    ))
}

fn of<'a>(notes: &'a AttitudeJointNotes, kinds: &[EnvelopeQuantity]) -> Vec<&'a EnvelopeUse> {
    notes
        .uses
        .iter()
        .filter(|u| kinds.contains(&u.quantity))
        .collect()
}

/// 姿勢変更の慣性の判定文（情報）。関節の走査が無ければ空。
pub fn inertia_check(notes: &AttitudeJointNotes) -> Vec<Check> {
    if notes.swept_joints == 0 {
        return Vec::new();
    }
    let used = of(notes, &[EnvelopeQuantity::Inertia]);
    let message = if used.is_empty() {
        "The inertia about the body axes does not change over the joint range; the written-pose values are used".to_owned()
    } else {
        format!(
            "The slew time uses the largest moment of inertia over the joint range (the written pose is the reference): {}",
            list(&used, |u| format!("about {}", axis_name(u.axis)))
        )
    };
    let mut out = vec![Check::new(
        "joint_envelope_inertia",
        "Inertia over the joint range",
        Verdict::Ok,
        message,
    )];
    out.extend(combined(notes));
    out
}

/// 擾乱トルク（重力傾斜と、空力・太陽輻射圧・推力誤差の腕）の判定文（情報）。関節の走査が無ければ空。
pub fn disturbance_checks(notes: &AttitudeJointNotes) -> Vec<Check> {
    if notes.swept_joints == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let gg = of(notes, &[EnvelopeQuantity::PrincipalSpread]);
    out.push(Check::new(
        "joint_envelope_gravity_gradient",
        "Gravity gradient over the joint range",
        Verdict::Ok,
        match gg.first() {
            Some(u) => format!(
                "The gravity-gradient torque uses the inertia tensor at the largest difference of principal moments over the joint range: {}",
                use_text(u)
            ),
            None => "The difference of principal moments does not grow over the joint range; the written-pose inertia is used".to_owned(),
        },
    ));
    let com = of(
        notes,
        &[
            EnvelopeQuantity::CentreOfMassMin,
            EnvelopeQuantity::CentreOfMassMax,
        ],
    );
    out.push(Check::new(
        "joint_envelope_arm",
        "Torque arms over the joint range",
        Verdict::Ok,
        if com.is_empty() {
            "The centre of mass does not move over the joint range; the written-pose arms are used".to_owned()
        } else {
            format!(
                "The aerodynamic, solar-pressure and thrust-error torques use, of the corners of the centre-of-mass range over the joint range, the one with the largest torque (the range is a box of per-axis extremes): {}",
                list(&com, |u| {
                    let side = if u.quantity == EnvelopeQuantity::CentreOfMassMin {
                        "minimum"
                    } else {
                        "maximum"
                    };
                    format!("{side} {}", axis_name(u.axis))
                })
            )
        },
    ));
    out.extend(combined(notes));
    out
}
