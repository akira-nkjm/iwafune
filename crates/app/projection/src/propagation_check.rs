//! `propagator = "numerical"` を書いた要素の軌道が数値伝播にできず J2 のままになるときの `fune check` の警告と、機体の値が足りず
//! 抗力・太陽輻射圧を外すときの `fune check` の情報（設計は有効なので警告にしない）。
//! 判断は `OrbitSpec::with_numerical_mean`・`ForceConfig::element_orbit_with_craft`（sat-astro）のもの。記録は `propagation`。

use crate::context::Context;
use crate::missing::MissingInputs;
use fune_model::design::{EntityKey, PropagatorKind};
use fune_model::path::SettingPath;
use fune_model::{Design, Diagnostic, Resolved, Target};
use sat_astro::force::LeftOutForce;

/// `propagator = "numerical"` を書いた軌道（設計の軌道と、軌道を持つフェーズ）のうち、数値伝播にできず J2 のままになるものの警告
/// （`setting.not_applied`。理由つき）。数値伝播にできるものは何も言わない。軌道が書き切れていない（要素が足りない）ものも言わない
/// （足りない入力は解析が知らせる）。
pub fn check(design: &Design, resolved: &Resolved) -> Vec<Diagnostic> {
    let bare = Context::bare(design, resolved);
    let mut out = Vec::new();
    let mut one = |ctx: &Context<'_>, entity: EntityKey, keys: &[&str], target: Target| {
        let wants = ctx
            .orbit_settings()
            .is_some_and(|o| o.propagator == Some(PropagatorKind::Numerical));
        if !wants {
            return;
        }
        let Some(spec) = ctx.orbit(&mut MissingInputs::new()) else {
            return;
        };
        let built = crate::craft_forces::element_orbit_forces(ctx, spec.central).and_then(|f| {
            spec.with_numerical_mean(f.forces.clone())
                .map(|_| f.left_out)
        });
        let at = design.source_map.locate(&entity, keys);
        match built {
            Err(e) => out.push(
                Diagnostic::warning("setting.not_applied", not_applied_message(&e.to_string()))
                    .with_target(target)
                    .at(at),
            ),
            Ok(left_out) if !left_out.is_empty() => out.push(
                Diagnostic::info("propagation.force_left_out", left_out_message(&left_out))
                    .with_target(target)
                    .at(at),
            ),
            Ok(_) => {}
        }
    };
    if design.conditions.orbit.is_some() {
        one(
            &bare,
            EntityKey::Setting(SettingPath::conditions(&["orbit"])),
            &["propagator"],
            SettingPath::conditions(&["orbit", "propagator"]).into(),
        );
    }
    for phase in design.ordered_phases() {
        if phase.orbit.is_some() {
            one(
                &bare.in_phase(phase),
                EntityKey::Phase(phase.id.as_str().to_owned()),
                &["orbit", "propagator"],
                Target::phase(phase.id.as_str(), Some("orbit.propagator")),
            );
        }
    }
    out
}

/// 数値伝播にできないときの警告の文。解析の結果の注意（service）も同じ理由を載せる。
fn not_applied_message(reason: &str) -> String {
    format!(
        "propagator = \"numerical\" is not applied to this orbit, so the analyses propagate it with the J2 secular terms (j2): {reason}"
    )
}

/// 力を外すときの情報の文（外した力と理由は `LeftOutForce::describe`。結果の注意 `orbit_propagation` も同じ句を載せる）。
fn left_out_message(left_out: &[LeftOutForce]) -> String {
    let list: Vec<String> = left_out.iter().map(LeftOutForce::describe).collect();
    format!(
        "The numerical propagation of this orbit does not include every spacecraft force ({}); the other forces are applied",
        list.join("; ")
    )
}
