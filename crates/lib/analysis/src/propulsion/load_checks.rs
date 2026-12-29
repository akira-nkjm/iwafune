//! 書いた搭載量の判定（`propulsion.propellant` の `checks`）。搭載量が必要な量のとき（書いてないとき）は何も出さない
//! （その量は必要な分だけを積むので、足りなくならない）。
//!
//! - `load_unwritten`（違反）: 搭載量を書いたタンクがあるのに、推薬が要るタンクに書いていない（空のタンクは 0 と書く）。
//! - `propellant_exhausted`（違反）: 設計の列が、書いた搭載量（残留を除く）を使い切る。完了できない最初のマヌーバと足りない量を示す。
//! - `propellant_margin`（余裕）: 搭載量 / 必要な量 − 1。必要な量は `使った量 × (1 + 残る割合)`（警告の幅 [`PROPELLANT_MARGIN_WARNING`]）。
//!
//! 容量を超える搭載量は、容積の判定 `tank_volume`（`tank_group`・`tank_load`）が違反にする。

use super::input::{PROPELLANT_MARGIN_WARNING, PropulsionInput};
use super::load::LoadBasis;
use super::tank_load::Need;
use super::tank_use::TankAccount;
use crate::budget::UncountedUnloading;
use crate::spec::{Check, Verdict, margin_verdict, quantity_text, ratio_margin};
use sat_units::typed::Mass;

/// 書いた搭載量の判定。`short` は、必要な量にアンロードの推薬を数えられなかったタンク（数えた使う量が 0 でも、余裕を確かめられないと知らせる）。
pub(super) fn checks(
    input: &PropulsionInput,
    basis: LoadBasis,
    residual: f64,
    (needs, account): (&[Need], &[TankAccount]),
    short: &[String],
) -> Vec<Check> {
    if basis == LoadBasis::Required {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, tank) in input.tanks.iter().enumerate() {
        let id = &tank.id;
        let Some(loaded) = tank.loaded.map(|m| m.value()) else {
            if needs[i].needed() > 0.0 {
                out.push(Check::new(
                    "load_unwritten",
                    "Tank load",
                    Verdict::Violation,
                    format!(
                        "Tank {id} has no written load, while other tanks do; write its load (0 kg for an empty tank)"
                    ),
                ));
            }
            continue;
        };
        let a = &account[i];
        if let Some(s) = &a.short {
            let when = s.maneuver.as_ref().map_or_else(
                || "The unloading propellant".to_owned(),
                |m| format!("Maneuver {m}"),
            );
            out.push(Check::new(
                "propellant_exhausted",
                "Propellant remaining",
                Verdict::Violation,
                format!(
                    "{when} cannot be completed: tank {id} is short by {}",
                    quantity_text::<Mass>(s.kg)
                ),
            ));
        } else if a.used > 0.0 || short.contains(id) {
            let needed = (1.0 + residual) * a.used;
            let margin = ratio_margin(loaded, needed);
            let verdict = margin.map_or(Verdict::Ok, |m| {
                margin_verdict(m.value(), PROPELLANT_MARGIN_WARNING)
            });
            let check = Check::new(
                "propellant_margin",
                "Propellant remaining",
                verdict,
                format!(
                    "Tank {id}: loaded {} / needed {}",
                    quantity_text::<Mass>(loaded),
                    quantity_text::<Mass>(needed)
                ),
            )
            .with_ratio_margin(margin);
            out.push(if short.contains(id) {
                UncountedUnloading::hold_check(check)
            } else {
                check
            });
        }
    }
    out
}
