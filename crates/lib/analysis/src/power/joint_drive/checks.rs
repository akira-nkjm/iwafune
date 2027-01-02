//! `power.joint_drive` の判定: 書かれた駆動の時間が足りるか（`joint_drive_time:<関節>`）と、総回転数の定格
//! （`joint_life:<関節>`）。

use super::{DRIVING_STATE, JointDriveInput, JointDriveLife, JointDriveUse};
use crate::spec::{Check, Verdict, quantity_text, ratio_margin_verdict};
use sat_units::typed::Fraction;

/// 総回転数の余裕の警告の幅（スラスタの定格 `propulsion::input::RATING_MARGIN_WARNING` と同じ値）。
const LIFE_MARGIN_WARNING: Fraction = Fraction::new(0.25);

/// 時間の割合を比べるときの丸めの余裕。
const TIME_TOLERANCE: f64 = 1e-9;

pub(super) fn all(
    input: &JointDriveInput,
    joints: &[JointDriveLife],
    by_mode: &[JointDriveUse],
) -> Vec<Check> {
    joints
        .iter()
        .flat_map(|life| {
            let rows: Vec<&JointDriveUse> = by_mode
                .iter()
                .filter(|u| u.joint == life.id && u.revolutions_per_day.value() > 0.0)
                .collect();
            [Some(time_check(input, &life.id, &rows)), life_check(life)]
        })
        .flatten()
        .collect()
}

/// 書かれた駆動の時間が、回るのに要る時間に足りるか。`rows` は関節が回るモードの行。
fn time_check(input: &JointDriveInput, id: &str, rows: &[&JointDriveUse]) -> Check {
    let check = |verdict, message: String| {
        Check::new(
            &sat_checkkey::joint_drive_time(id),
            &format!("Drive time of joint {id}"),
            verdict,
            message,
        )
    };
    if rows.is_empty() {
        return check(Verdict::Ok, format!("The joint {id} does not turn"));
    }
    let powered = input.drives.iter().any(|d| {
        d.id == id
            && d.power
                .as_ref()
                .is_some_and(|p| p.get(DRIVING_STATE).is_some())
    });
    if !powered {
        return check(
            Verdict::Ok,
            format!(
                "The power and the heat of the drive are not counted: {id} has no power for the state `{DRIVING_STATE}`"
            ),
        );
    }
    let written = |u: &JointDriveUse| u.drive_time_written.map_or(0.0, Fraction::value);
    let short: Vec<String> = rows
        .iter()
        .filter_map(|u| match u.drive_time_needed {
            Some(needed) if written(u) + TIME_TOLERANCE < needed.value() => Some(format!(
                "{} (written {}, needed {})",
                u.mode,
                quantity_text::<Fraction>(written(u)),
                quantity_text::<Fraction>(needed.value())
            )),
            None if written(u) == 0.0 => Some(format!("{} (written 0 %)", u.mode)),
            _ => None,
        })
        .collect();
    if !short.is_empty() {
        return check(
            Verdict::Warning,
            format!(
                "The modes give the state `{DRIVING_STATE}` less time than the joint {id} turns, so the power balance and the thermal analyses count too little: {}",
                short.join(", ")
            ),
        );
    }
    let unknown = rows.iter().any(|u| u.drive_time_needed.is_none());
    check(
        Verdict::Ok,
        if unknown {
            format!(
                "Every mode in which the joint {id} turns gives the state `{DRIVING_STATE}` some time. Whether it is enough is not known without a max_rate"
            )
        } else {
            format!(
                "Every mode in which the joint {id} turns gives the state `{DRIVING_STATE}` enough time"
            )
        },
    )
}

/// 総回転数と定格（定格が無ければ判定しない）。
fn life_check(life: &JointDriveLife) -> Option<Check> {
    let rated = life.rated_revolutions?;
    let (key, label) = (
        sat_checkkey::joint_life(&life.id),
        format!("Turns of joint {}", life.id),
    );
    let Some(used) = life.mission_revolutions else {
        return Some(Check::new(
            &key,
            &label,
            Verdict::Warning,
            format!(
                "The rating ({:.0} turns) is not compared, because the design has no mission duration",
                rated.value()
            ),
        ));
    };
    Some(
        Check::new(
            &key,
            &label,
            ratio_margin_verdict(life.revolutions_margin, LIFE_MARGIN_WARNING),
            format!(
                "Used {:.0} turns / rated {:.0} turns, with the whole mission in mode {}",
                used.value(),
                rated.value(),
                life.mode
            ),
        )
        .with_ratio_margin(life.revolutions_margin),
    )
}
