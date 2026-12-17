//! タンクの推薬とスラスタの推薬の名前の食い違いの検査（`propulsion.tank_propellant`）。読み取りは [`super::tank_refs`]。
//! 部品が無い・役割が違う誤りは `fune_model::check`（`ref.part`・`propulsion.tank_role`）が、どのスラスタも取らないタンクは
//! `propulsion.propellant`（`tank_unused`）が見る。

use super::tank_refs::{named, thrusters};
use crate::context::Context;
use fune_model::design::EntityKey;
use fune_model::design::refs::TANK_ATTR;
use fune_model::resolve::{Resolved, ResolvedPart, SiValue};
use fune_model::{Design, Diagnostic, Target};

/// 推薬の名前（`propellant` の列挙・文字列）。
fn propellant(p: &ResolvedPart) -> Option<&str> {
    match p.value("propellant")? {
        SiValue::Enum(s) | SiValue::Text(s) => Some(s.as_str()),
        _ => None,
    }
}

/// タンクの推薬の名前とスラスタの推薬の名前の食い違いの警告（どちらかに名前が無ければ言わない）。
pub fn check(design: &Design, resolved: &Resolved) -> Vec<Diagnostic> {
    let Ok(ctx) = Context::new(design, resolved, None) else {
        return Vec::new();
    };
    let named: Vec<(&ResolvedPart, String)> = thrusters(&ctx)
        .into_iter()
        .filter_map(|p| named(&ctx, p).map(|t| (p, t)))
        .collect();
    let mut out = Vec::new();
    for (p, tank) in &named {
        let Some(t) = resolved.parts.get(tank.as_str()) else {
            continue;
        };
        if let (Some(a), Some(b)) = (propellant(p), propellant(t))
            && a != b
        {
            out.push(
                Diagnostic::warning(
                    "propulsion.tank_propellant",
                    format!(
                        "Thruster `{}` uses {a}, but its tank `{tank}` holds {b}",
                        p.id
                    ),
                )
                .with_target(Target::attr(&p.id, TANK_ATTR))
                .at(design
                    .source_map
                    .locate(&EntityKey::Part(p.id.clone()), &["attr", TANK_ATTR])),
            );
        }
    }
    out
}
