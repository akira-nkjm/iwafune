//! 系ごとのモードの見方（電源の消費電力・C&DH のデータの発生量・熱の発熱・AOCS の姿勢則）。
//! 値・合計・判定はここで作り、web は並べるだけ（`POST /system_modes/{system}`）。

mod aocs;
mod devices;
mod failure;
mod heat;
mod power;

use crate::dto::{BudgetKind, ModeSummaryScope, SystemModesRequest};
use crate::error::Result;
use crate::mode_systems::mode_systems;
use crate::session::Session;
use crate::workspace::{Snapshot, Workspace};
pub use failure::fails;
use fune_model::Target;
use fune_model::path::SettingPath;
use fune_projection::malformed::checked_into;

/// 系別のモード表示（POST /system_modes/{system}）。下書きは保存と同じ Op を書き込まずに当てる。
/// `req.analyzed` が真なら、電源は解析も回してモードごとの電力の行き先・判定・グラフを足す（`req.case` のケースで）。
pub fn system_modes(
    ws: &Workspace,
    system: sat_analysis::spec::System,
    req: &SystemModesRequest,
) -> Result<crate::dto::SystemModesView> {
    let session = Session::open(ws, &req.ops)?;
    let snapshot = session.snapshot();
    let analyzed_power = req.analyzed && system == sat_analysis::spec::System::Power;
    let case = req.case.as_deref();
    if analyzed_power && let Some(id) = case {
        snapshot.require_case(id)?;
    }
    let mut view = system_modes_of(snapshot, system)?;
    if analyzed_power {
        view.checks = power::attach(&session, case, &mut view.modes)?;
    }
    view.summary = summary_rows(system, req.summary);
    Ok(view)
}

/// 表の足もとの行（系ごとの見せ方はここだけ。web は系の名前や行の見出しで選ばない）。
/// 電源は合計・使用可能電力・余裕（判定は余裕の行）、C&DH と熱は合計 1 行（判定付き）、AOCS は専用のカードなので行なし。
/// `scope` が `Totals` なら、電源は合計の行だけ（ほかの系は元から合計だけなので同じ）。
fn summary_rows(
    system: sat_analysis::spec::System,
    scope: ModeSummaryScope,
) -> Vec<crate::dto::ModeSummaryRow> {
    use crate::dto::{ModeSummaryField as F, ModeSummaryLabel as L, ModeSummaryRow};
    use sat_analysis::spec::System;
    let row = |label, field, verdict| ModeSummaryRow {
        label,
        field,
        verdict,
    };
    match system {
        System::Power if scope == ModeSummaryScope::Totals => vec![row(L::Power, F::Total, false)],
        System::Power => vec![
            row(L::Power, F::Total, false),
            row(L::Available, F::Available, false),
            row(L::Margin, F::Margin, true),
        ],
        System::Cdh => vec![row(L::DataRate, F::Total, true)],
        System::Thermal => vec![row(L::Heat, F::Total, true)],
        _ => Vec::new(),
    }
}

fn system_modes_of(
    s: &Snapshot,
    system: sat_analysis::spec::System,
) -> Result<crate::dto::SystemModesView> {
    use crate::dto::{SystemModeView, SystemModesView};
    use sat_analysis::spec::{System, Verdict};
    if !mode_systems().contains(&system) {
        return Err(crate::error::ServiceError::InvalidInput(
            "This subsystem has no mode view".into(),
        ));
    }
    if system == System::Aocs {
        let modes = aocs::views(s)?;
        let mut missing = if modes.is_empty() {
            aocs::unreadable_without_modes(s)
        } else {
            fune_projection::MissingInputs::new()
        };
        // 読めなかったモードにはカードが無いので、ここで知らせる
        let bare = fune_projection::Context::bare(&s.design, &s.resolved);
        checked_into(&bare, &mut missing, |ctx, _| {
            ctx.ordered_modes();
        });
        return Ok(SystemModesView {
            system,
            modes,
            missing: crate::fixes::complete(s, missing.into_vec()),
            checks: Vec::new(),
            summary: summary_rows(system, ModeSummaryScope::All),
        });
    }
    let ctx = fune_projection::Context::bare(&s.design, &s.resolved);
    let mut modes = Vec::new();
    let mut missing = fune_projection::MissingInputs::new();
    if system == System::Power {
        // 読めない値は 0 として数え、違反の判定にだけ使う（部品の値と合計は下で消す）
        let input = checked_into(
            &ctx,
            &mut missing,
            fune_projection::power::mode_load_readable,
        );
        let out = sat_analysis::catalog::run_typed::<sat_analysis::power::ModeLoad>(&input)
            .map_err(mode_analysis_error)?;
        let unreadable = Unreadable::of(&missing);
        // 上限を決める配分か、合計に掛ける成長余裕（方針。使うモードだけ）のファイルが読めなければ、部品の値だけを出す
        if let Err(files) = crate::budget::require_budget_files(&ctx, BudgetKind::Power) {
            missing.extend(files);
        }
        let unread = |keys: &[&str]| missing.contains(&SettingPath::budget(keys).into());
        let (unread_allocation, unread_policy) = (unread(&[]), unread(&["policy"]));
        let unread_limit = !s.design.unread_budget_limits(BudgetKind::Power).is_empty();
        for mode in out.modes {
            let mut sunlit = power_mode_values(&s.design, &mode, false)?;
            let mut eclipse = power_mode_values(&s.design, &mode, true)?;
            for part in &input.parts {
                sunlit.parts.entry(part.id.clone()).or_insert(None);
                eclipse.parts.entry(part.id.clone()).or_insert(None);
            }
            if unreadable.incomplete {
                // 読めない消費電力があれば、その部品の値と、合計と余裕は無し（読めた値だけの部分和にしない）。部分和でも上限を超えていれば違反は残る
                for view in [&mut sunlit, &mut eclipse] {
                    for id in &unreadable.parts {
                        view.parts.insert(id.clone(), None);
                    }
                    unreadable.hide_total(view);
                }
            }
            // 上限の要求が読めなければ、合計は出せるが余裕は分からない（読めた要求の上限を超えていれば違反は残る）
            if unread_limit {
                for view in [&mut sunlit, &mut eclipse] {
                    view.verdict =
                        Verdict::worst(view.verdict.into_iter().chain([Verdict::Warning]));
                    view.available = None;
                    view.margin = None;
                }
            }
            for (view, in_eclipse) in [(&mut sunlit, false), (&mut eclipse, true)] {
                if unread_allocation || unread_policy && uses_growth(s, &mode, in_eclipse) {
                    view.verdict = Some(Verdict::Warning);
                    view.total = None;
                    view.available = None;
                    view.margin = None;
                }
            }
            modes.push(SystemModeView {
                id: mode.id.clone(),
                sunlit,
                eclipse,
                aocs: None,
                power: None,
            });
        }
    } else {
        modes = matrix_modes(&ctx, system, &mut missing)?;
    }
    Ok(SystemModesView {
        system,
        modes,
        missing: crate::fixes::complete(s, missing.into_vec()),
        checks: Vec::new(),
        summary: summary_rows(system, ModeSummaryScope::All),
    })
}

fn matrix_modes(
    ctx: &fune_projection::Context<'_>,
    system: sat_analysis::spec::System,
    missing: &mut fune_projection::MissingInputs,
) -> Result<Vec<crate::dto::SystemModeView>> {
    use crate::dto::SystemModeView;
    use sat_analysis::spec::System;
    // 読めない値はモードによらないので、モードごとの処理の外で 1 回だけ調べる（モードの無い設計でも不足入力になる）
    let data = match system {
        System::Cdh => DataRates::read(ctx, missing),
        _ => DataRates::default(),
    };
    let heat = match system {
        System::Thermal => heat::HeatSources::read(ctx, missing),
        _ => heat::HeatSources::default(),
    };
    let mut modes = Vec::new();
    // 読めなかったモードには行が無いので、不足入力で知らせる
    for mode in checked_into(ctx, missing, |ctx, _| ctx.modes()) {
        let (sunlit, eclipse) = match system {
            System::Cdh => (
                data.mode_values(&mode)?,
                data.mode_values(&mode.in_eclipse())?,
            ),
            System::Thermal => (
                heat.mode_values(mode.clone())?,
                heat.mode_values(mode.in_eclipse())?,
            ),
            _ => (Default::default(), Default::default()),
        };
        modes.push(SystemModeView {
            id: mode.id.clone(),
            sunlit,
            eclipse,
            aocs: None,
            power: None,
        });
    }
    Ok(modes)
}

/// 不足入力のうち、モードの値の合計を出せなくするもの。
#[derive(Default)]
struct Unreadable {
    /// 書かれているのに読めない値を持つ部品と、ファイルごと読めなかった部品
    parts: std::collections::BTreeSet<String>,
    /// 合計に足りない部品があるか（`parts` のほか、カタログ品・種別・`fune.toml` が読めず、どの部品の値が無いか分からないときも）
    incomplete: bool,
}

impl Unreadable {
    fn of(missing: &fune_projection::MissingInputs) -> Self {
        let all = missing.clone().into_vec();
        let shared = all.iter().any(|m| {
            matches!(
                m.target,
                Some(Target::Catalog { .. } | Target::KindDef { .. } | Target::Project)
            )
        });
        let parts: std::collections::BTreeSet<String> =
            all.into_iter().filter_map(|m| m.part).collect();
        Self {
            incomplete: shared || !parts.is_empty(),
            parts,
        }
    }

    /// 足りない部品があれば、合計と余裕を消して警告にする（読めた部品だけの部分和にしない。違反の判定は残す）。
    fn hide_total(&self, view: &mut crate::dto::ModeValuesView) {
        use sat_analysis::spec::Verdict;
        if self.incomplete {
            view.verdict = Verdict::worst(view.verdict.into_iter().chain([Verdict::Warning]));
            view.total = None;
            view.margin = None;
        }
    }
}

fn mode_analysis_error(e: sat_analysis::spec::AnalysisError) -> crate::error::ServiceError {
    crate::error::ServiceError::Analysis(e.to_string())
}

/// 共通のモード値。集計と欠損の判定はサービスで済ませ、Web に渡す。
fn mode_values(
    parts: impl IntoIterator<Item = (String, Option<f64>)>,
    dimension: &str,
    checks: &[sat_analysis::spec::Check],
) -> crate::dto::ModeValuesView {
    use sat_analysis::spec::Verdict;
    let parts: std::collections::BTreeMap<_, _> = parts.into_iter().collect();
    let total = parts.values().flatten().copied().reduce(|a, b| a + b);
    let incomplete = parts.is_empty() || parts.values().any(Option::is_none);
    let verdict = Verdict::worst(checks.iter().map(|c| c.verdict).chain([if incomplete {
        Verdict::Warning
    } else {
        Verdict::Ok
    }]));
    let q = |v| crate::units::quantity_auto(v, dimension);
    crate::dto::ModeValuesView {
        parts: parts
            .into_iter()
            .map(|(id, value)| (id, value.map(q)))
            .collect(),
        total: total.map(q),
        verdict,
        ..Default::default()
    }
}

/// モードの合計が、方針の成長余裕を使うか（成熟度を書いた部品の、0 でない値を数えている）。
fn uses_growth(
    s: &Snapshot,
    mode: &sat_analysis::power::mode_load::ModeLoadMode,
    eclipse: bool,
) -> bool {
    crate::budget::mode_items(mode, eclipse).iter().any(|item| {
        let part = s.resolved.parts.get(item.id.as_str());
        item.value != 0.0 && part.is_some_and(|p| p.maturity.is_some())
    })
}

fn power_mode_values(
    design: &fune_model::design::Design,
    mode: &sat_analysis::power::mode_load::ModeLoadMode,
    eclipse: bool,
) -> Result<crate::dto::ModeValuesView> {
    use sat_units::typed::{NamedKind, Power};
    let parts = mode.parts.iter().map(|p| {
        (
            p.part.clone(),
            if eclipse { p.mean_eclipse } else { p.mean }.map(|v| v.value()),
        )
    });
    let mut view = mode_values(parts, Power::name(), &mode.checks);
    let result = crate::budget::mode_rollup(design, mode, eclipse)?;
    let q = |v| crate::units::quantity_auto(v, Power::name());
    if !result.rows.is_empty() {
        view.total = Some(q(result.total_with_growth));
    }
    view.available = result.allowed.map(q);
    view.margin = view.total.as_ref().and(result.margin.map(q));
    view.verdict =
        sat_analysis::spec::Verdict::worst(view.verdict.into_iter().chain(result.verdict));
    Ok(view)
}

/// HK とミッションの発生レート（圧縮・パケット化前）の部品と、書かれているのに読めないレート（単位が読めない、など）を持つ部品。
/// 既存の射影と台数評価を使う。
#[derive(Default)]
struct DataRates {
    parts: Vec<sat_analysis::cdh::data_budget::DataBudgetPart>,
    unreadable: Unreadable,
}

impl DataRates {
    /// 読めないレートは `missing` に足す。
    fn read(
        ctx: &fune_projection::Context<'_>,
        missing: &mut fune_projection::MissingInputs,
    ) -> Self {
        let mut found = fune_projection::MissingInputs::new();
        let parts = checked_into(ctx, &mut found, fune_projection::cdh::data_parts);
        let unreadable = Unreadable::of(&found);
        missing.extend(found);
        Self { parts, unreadable }
    }

    /// 1 モードの値。読めないレートの部品は、0 にせず値なしにする（合計は無し・警告）。
    fn mode_values(
        &self,
        mode: &sat_analysis::modes::ModeDef,
    ) -> Result<crate::dto::ModeValuesView> {
        use sat_units::typed::{DataRate, NamedKind};
        let (rates, checks) = sat_analysis::cdh::data_budget::mode_part_rates(mode, &self.parts)
            .map_err(mode_analysis_error)?;
        let values = self.parts.iter().zip(rates).map(|(p, rates)| {
            (
                p.id.clone(),
                rates[0]
                    .zip(rates[1])
                    .map(|(hk, mission)| hk + mission)
                    .filter(|_| !self.unreadable.parts.contains(&p.id)),
            )
        });
        let mut view = mode_values(values, DataRate::name(), &checks);
        self.unreadable.hide_total(&mut view);
        Ok(view)
    }
}

/// 系の ID を既存の model と analysis の対応で読む。
pub fn parse_system(text: &str) -> Result<sat_analysis::spec::System> {
    let system = text
        .parse()
        .map_err(|e: fune_model::enum_text::EnumTextError| {
            crate::error::ServiceError::InvalidInput(e.to_string())
        })?;
    Ok(fune_projection::system::to_analysis(system))
}

#[cfg(test)]
mod aocs_tests;
#[cfg(test)]
mod tests;
