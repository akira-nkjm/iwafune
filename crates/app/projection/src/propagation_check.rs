//! `propagator = "numerical"` を書いた要素の軌道が数値伝播にできず J2 のままになるときの `fune check` の警告。
//! 判断は `OrbitSpec::with_numerical_mean`（sat-astro）のもの。記録は `propagation`。

use crate::context::Context;
use crate::missing::MissingInputs;
use fune_model::design::{EntityKey, PropagatorKind};
use fune_model::path::SettingPath;
use fune_model::{Design, Diagnostic, Resolved, Target};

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
        if let Err(e) = spec.with_numerical_mean() {
            out.push(
                Diagnostic::warning("setting.not_applied", not_applied_message(&e.to_string()))
                    .with_target(target)
                    .at(design.source_map.locate(&entity, keys)),
            );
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
