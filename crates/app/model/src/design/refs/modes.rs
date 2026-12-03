//! 参照の索引のうち、モード・フェーズ・形態の ID の参照元。親（`refs.rs`）の `Design::references` が引く。参照元の種類は [`RefSite`]。

use super::RefSite;
use crate::design::Design;

impl Design {
    pub(super) fn mode_refs(&self, id: &str) -> Vec<RefSite> {
        let mut out: Vec<RefSite> = self
            .cases
            .values()
            .filter(|c| c.mode.as_ref().is_some_and(|m| m.as_str() == id))
            .map(|c| RefSite::CaseMode {
                case: c.id.to_string(),
            })
            .collect();
        let analysis = &self.analysis;
        if let Some(p) = &analysis.power {
            if p.mode_share.contains_key(id) {
                out.push(RefSite::PowerModeShare);
            }
            out.extend(
                p.sequence
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.mode == id)
                    .map(|(index, _)| RefSite::PowerSequence { index }),
            );
            for (name, s) in &p.sequences {
                out.extend(
                    s.segments
                        .iter()
                        .enumerate()
                        .filter(|(_, seg)| seg.mode == id)
                        .map(|(index, _)| RefSite::PowerNamedSequence {
                            sequence: name.clone(),
                            index,
                        }),
                );
            }
            if p.base_mode.as_deref() == Some(id) {
                out.push(RefSite::PowerBaseMode);
            }
        }
        if analysis
            .aocs
            .as_ref()
            .is_some_and(|a| a.law.contains_key(id))
        {
            out.push(RefSite::AttitudeLaw);
        }
        if let Some(t) = &analysis.thermal {
            out.extend(
                t.cases
                    .iter()
                    .filter(|(_, c)| c.mode.as_deref() == Some(id))
                    .map(|(case, _)| RefSite::ThermalCaseMode { case: case.clone() }),
            );
        }
        out.extend(
            self.maneuvers
                .values()
                .filter(|m| {
                    m.constraints
                        .mode
                        .as_ref()
                        .is_some_and(|x| x.as_str() == id)
                })
                .map(|m| RefSite::ManeuverMode {
                    maneuver: m.id.to_string(),
                }),
        );
        for p in self.phases.values() {
            if p.modes.iter().any(|m| m.as_str() == id) {
                out.push(RefSite::PhaseMode {
                    phase: p.id.to_string(),
                });
            }
            if p.law.contains_key(id) {
                out.push(RefSite::PhaseLaw {
                    phase: p.id.to_string(),
                });
            }
        }
        out
    }

    /// フェーズを指しているケース。
    pub(super) fn phase_refs(&self, id: &str) -> Vec<RefSite> {
        self.cases
            .values()
            .filter(|c| c.phase.as_ref().is_some_and(|p| p.as_str() == id))
            .map(|c| RefSite::CasePhase {
                case: c.id.to_string(),
            })
            .collect()
    }

    /// 形態を指している打ち上げ条件とフェーズ。
    pub(super) fn configuration_refs(&self, id: &str) -> Vec<RefSite> {
        let matches = |c: Option<&crate::Id<crate::design::configuration::Configuration>>| {
            c.is_some_and(|c| c.as_str() == id)
        };
        let launch = matches(
            self.conditions
                .launch
                .as_ref()
                .and_then(|s| s.configuration.as_ref()),
        );
        launch
            .then_some(RefSite::LaunchConfiguration)
            .into_iter()
            .chain(
                self.phases
                    .values()
                    .filter(|p| matches(p.configuration.as_ref()))
                    .map(|p| RefSite::PhaseConfiguration {
                        phase: p.id.to_string(),
                    }),
            )
            .chain(self.acknowledged_refs(|a| a.configuration.as_deref() == Some(id), false))
            .collect()
    }
}
