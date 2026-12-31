//! 関節の表（`joints`）。定義の表（部品・軸・則・向ける方向か固定角・可動範囲・この軌道で使う角度）はケースごと、
//! 可動範囲での重心と主慣性モーメントの範囲の表はケースによらない 1 つ。角度の時間変化の図はケースごとに 1 枚。
//! 定義は設計の `[joint]`（書かれた文字列）、使う角度は `power.orbit_generation` の `joint_angles`、図は同じ解析の時系列
//! （`joint:<部品>`）、範囲は
//! `structure.mass_properties` の `joint_sweeps` と `joint_combination` の型付きの出力をそのまま使う（ここで物理は再計算しない）。
//! 関節が 1 つも無い設計は、既定の項目に入らない（`has_joints`）。明示して頼まれたときは「算出できません」の注記つきで出す。

use super::column::{display, label_of};
use super::common::{
    Counted, effective, empty_table, footer, note_unavailable, part_name, remember_case, run,
};
use super::{Ctx, Out, history};
use crate::dto::{JointOverrideView, JointView, ReportItem};
use crate::error::Result;
use crate::query::pose::joint_view;
use fune_model::design::{JointLaw, JointOverrideSite};
use fune_model::resolve::{DEFAULT_ANGLE_RAD, JointTravel};
use fune_report::chart::{Chart, Limit, Panel, Series};
use fune_report::labels::{Text, t, tr};
use fune_report::model::{Align, Cell, Column, Row, RowStyle, Table};
use sat_analysis::power::orbit_generation::{OrbitGeneration, OrbitGenerationOutput};
use sat_analysis::spec::ChannelKind;
use sat_analysis::structure::mass_properties::{
    MassProperties, MassPropertiesCombination, MassPropertiesEnvelope, MassPropertiesJointSweep,
};
use sat_astro::orbit::Cycle;
use sat_units::parse_unit;

/// 表の `variant`（定義の表・質量特性の範囲の表）。テンプレートの `joint-table` と `joint-mass-table` が引く。
const VARIANT_JOINTS: &str = "joints";
const VARIANT_MASS: &str = "mass";

/// 設計に関節を持つ部品があるか（既定の項目に入れるかどうか）。
pub(super) fn has_joints(ctx: &Ctx) -> bool {
    ctx.snapshot()
        .design
        .parts
        .values()
        .any(|p| p.joint.is_some())
}

/// 関節を持つ部品（ID の順）と、その関節の書かれた形。
fn joints(ctx: &Ctx) -> Vec<(String, JointView)> {
    let design = &ctx.snapshot().design;
    design
        .parts
        .iter()
        .filter_map(|(id, p)| Some((id.to_string(), joint_view(design, p)?)))
        .collect()
}

/// 定義の表と、角度の時間変化の図（ケース 1 つ分）。
pub(super) fn build(ctx: &Ctx, case: Option<&str>, out: &mut Out) -> Result<()> {
    let run = run::<OrbitGeneration>(ctx, case)?;
    let case = effective(&run.result, case);
    remember_case(out, &case);
    let caption = tr(
        ctx.lang,
        Text::JointsCaption,
        &[&super::common::case_label(ctx, case.as_deref())],
    );
    let joints = joints(ctx);
    if joints.is_empty() {
        let reason = "the design has no joint";
        out.tables.push(variant(
            empty_table(ctx, ReportItem::Joints, case.as_deref(), caption, reason),
            VARIANT_JOINTS,
        ));
        note_unavailable(out, ReportItem::Joints, case.as_deref(), reason);
        angle_figure(ctx, case, Err(reason.to_owned()), out);
        return Ok(());
    }
    // 使う角度は電源の解析（そのケースの姿勢則）から。数えられないときも、定義の表は出す（使う角度の欄は「-」）
    let counted = match run.counted()? {
        Counted::Yes { input, output } => Ok((output, input.timeline.orbit().cycle())),
        Counted::No(reason) => Err(reason),
    };
    let used = counted.as_ref().ok().map(|(output, _)| *output);
    let rows = joints
        .iter()
        .flat_map(|(id, j)| {
            let overrides = j.overrides.iter().map(|o| override_row(ctx, id, j, o));
            std::iter::once(definition_row(ctx, id, j, used)).chain(overrides)
        })
        .collect();
    let mut notes = vec![t(ctx.lang, Text::JointsNote).to_owned()];
    notes.extend(footer(ctx));
    out.tables.push(Table {
        item: ReportItem::Joints,
        case: case.clone(),
        subject: None,
        variant: Some(VARIANT_JOINTS.to_owned()),
        caption,
        columns: definition_columns(ctx),
        rows,
        notes,
        unavailable: None,
    });
    angle_figure(ctx, case, counted, out);
    Ok(())
}

/// 関節の角度の時間変化の図（ケースごとに 1 枚。最初の軌道 1 周、繰り返さない軌道なら計算した期間の全体）。系列は `power.orbit_generation` の `joint:<部品>`（太陽電池か、影を落とす箱を
/// 動かす関節だけ）、
/// 破線は書かれた可動範囲、影は同じ解析の蝕の区間。
fn angle_figure(
    ctx: &Ctx,
    case: Option<String>,
    counted: std::result::Result<(&OrbitGenerationOutput, Cycle), String>,
    out: &mut Out,
) {
    let item = ReportItem::Joints;
    let caption = tr(
        ctx.lang,
        Text::JointAngleCaption,
        &[&super::common::case_label(ctx, case.as_deref())],
    );
    let chart = counted.and_then(|(output, cycle)| {
        angle_chart(ctx, output)
            .map(|chart| (chart, cycle))
            .ok_or_else(|| "the power analysis uses no joint".to_owned())
    });
    match chart {
        Ok((chart, cycle)) => {
            history::add_figure(ctx, out, item, case, caption, &chart);
            let note = match cycle {
                Cycle::Periodic { .. } => Text::JointAngleNote,
                Cycle::OneOff { .. } => Text::JointAngleNoteOneOff,
            };
            if let Some(figure) = out.figures.last_mut() {
                figure.notes.insert(0, t(ctx.lang, note).to_owned());
            }
        }
        Err(reason) => history::unavailable(ctx, out, item, case, caption, &reason),
    }
}

/// 角度の図の中身。角度の系列が無ければ `None`。
fn angle_chart(ctx: &Ctx, output: &OrbitGenerationOutput) -> Option<Chart> {
    const UNIT: &str = "deg";
    let from = |unit: &str, v: f64| parse_unit(unit).map_or(v, |u| u.from_si(v));
    // 周回ごとにほぼ同じ形なので、最初の 1 周だけを描く（1 周に満たない計算ならすべて。繰り返さない軌道の `period` は期間の全体）
    let end = output.period.value() * (1.0 + 1e-9);
    let n = output.series.t.partition_point(|&v| v <= end);
    let t_si = &output.series.t[..n];
    let tu = history::time_unit(t_si);
    let x: Vec<f64> = t_si.iter().map(|&v| from(&tu, v)).collect();
    let (mut series, mut limits) = (Vec::new(), Vec::new());
    for channel in &output.series.channels {
        let (ChannelKind::JointAngle, Some(id)) = (channel.kind, channel.subject.as_deref()) else {
            continue;
        };
        series.push(Series {
            label: part_name(ctx, id),
            x: x.clone(),
            y: channel
                .values
                .iter()
                .take(n)
                .map(|&v| from(UNIT, v))
                .collect(),
        });
        limits.extend(range_limit(ctx, id, |v| from(UNIT, v)));
    }
    if series.is_empty() {
        return None;
    }
    Some(Chart {
        x_label: format!("{} [{}]", t(ctx.lang, Text::Time), label_of(&tu)),
        panels: vec![Panel {
            y_label: format!("{} [{}]", t(ctx.lang, Text::JointAngle), label_of(UNIT)),
            series,
            limits,
        }],
        shade: history::shade(&output.eclipses, &tu, t_si.last().copied()),
        shade_label: t(ctx.lang, Text::Eclipse).to_owned(),
    })
}

/// 関節の可動範囲の破線（範囲が書かれていないか、読めなければ `None`）。
fn range_limit(ctx: &Ctx, id: &str, from: impl Fn(f64) -> f64) -> Option<Limit> {
    let part = ctx.snapshot().resolved.parts.get(id)?;
    let JointTravel::Range([lo, hi]) = part.joint.as_ref()?.range else {
        return None;
    };
    let span = format!("{} .. {}", display(lo, "Angle"), display(hi, "Angle"));
    Some(Limit {
        label: tr(ctx.lang, Text::JointRangeLegend, &[id, &span]),
        lo: Some(from(lo)),
        hi: Some(from(hi)),
    })
}

fn variant(mut table: Table, name: &str) -> Table {
    table.variant = Some(name.to_owned());
    table
}

fn definition_columns(ctx: &Ctx) -> Vec<Column> {
    let col = |text: Text, align| Column {
        header: t(ctx.lang, text).to_owned(),
        unit: None,
        align,
    };
    vec![
        col(Text::JointPart, Align::Left),
        col(Text::JointAxis, Align::Left),
        col(Text::JointLaw, Align::Left),
        col(Text::JointTarget, Align::Left),
        col(Text::JointRange, Align::Left),
        col(Text::JointUsed, Align::Left),
    ]
}

fn definition_row(ctx: &Ctx, id: &str, j: &JointView, used: Option<&OrbitGenerationOutput>) -> Row {
    // 使う角度: 電源の解析が出した角度の最小・最大。固定の関節は書かれた角度のまま
    let used_text = used
        .and_then(|o| o.joint_angles.iter().find(|a| a.id == id))
        .map(|a| {
            format!(
                "{} .. {}",
                display(a.min.value(), "Angle"),
                display(a.max.value(), "Angle")
            )
        })
        .unwrap_or_else(|| "-".to_owned());
    Row {
        style: RowStyle::Body,
        cells: vec![
            Cell::text(part_name(ctx, id)),
            Cell::text(j.axis.clone()),
            Cell::text(law_text(ctx, j.law)),
            Cell::text(target_text(j.law, j.track.as_ref(), j.angle.as_ref())),
            Cell::text(range_text(ctx, j)),
            Cell::text(used_text),
        ],
    }
}

/// 形態かモードの則の上書き 1 つの行（部品の行のすぐ後）。使う角度は部品の行がケースの則で出すので「-」。
fn override_row(ctx: &Ctx, id: &str, j: &JointView, o: &JointOverrideView) -> Row {
    let (text, site) = match &o.site {
        JointOverrideSite::Configuration(c) => (Text::JointInConfiguration, c),
        JointOverrideSite::Mode(m) => (Text::JointInMode, m),
    };
    Row {
        style: RowStyle::Body,
        cells: vec![
            Cell::text(tr(ctx.lang, text, &[&part_name(ctx, id), site])),
            Cell::text(j.axis.clone()),
            Cell::text(law_text(ctx, o.law)),
            Cell::text(target_text(o.law, o.track.as_ref(), o.angle.as_ref())),
            Cell::text(range_text(ctx, j)),
            Cell::text("-"),
        ],
    }
}

fn law_text(ctx: &Ctx, law: JointLaw) -> &'static str {
    let law = match law {
        JointLaw::SunTracking => Text::JointLawSunTracking,
        JointLaw::StationTracking => Text::JointLawStationTracking,
        JointLaw::Fixed => Text::JointLawFixed,
    };
    t(ctx.lang, law)
}

/// 向ける方向か、一定の角度（省いた角度は、解決と同じ既定の角度）。
fn target_text(law: JointLaw, track: Option<&String>, angle: Option<&String>) -> String {
    match law {
        JointLaw::SunTracking | JointLaw::StationTracking => track.cloned().unwrap_or_default(),
        JointLaw::Fixed => angle
            .cloned()
            .unwrap_or_else(|| display(DEFAULT_ANGLE_RAD, "Angle")),
    }
}

/// 可動範囲と、書かれていれば駆動の角速度の上限。
fn range_text(ctx: &Ctx, j: &JointView) -> String {
    let range = j
        .range
        .clone()
        .unwrap_or_else(|| t(ctx.lang, Text::JointFree).to_owned());
    match &j.max_rate {
        Some(rate) => tr(ctx.lang, Text::JointRangeAndRate, &[&range, rate]),
        None => range,
    }
}

/// 可動範囲での重心と主慣性モーメントの範囲の表（ケースによらない）。
pub(super) fn build_mass(ctx: &Ctx, out: &mut Out) -> Result<()> {
    let caption = t(ctx.lang, Text::JointMassCaption).to_owned();
    let run = run::<MassProperties>(ctx, None)?;
    let output = match run.counted()? {
        Counted::Yes { output, .. } => output,
        Counted::No(reason) => {
            out.tables.push(variant(
                empty_table(ctx, ReportItem::Joints, None, caption, &reason),
                VARIANT_MASS,
            ));
            note_unavailable(out, ReportItem::Joints, None, &reason);
            return Ok(());
        }
    };
    let mut rows = Vec::new();
    for sweep in &output.joint_sweeps {
        rows.extend(sweep_rows(ctx, sweep));
    }
    if let Some(c) = &output.joint_combination {
        rows.extend(combination_rows(ctx, c));
    }
    if rows.is_empty() {
        // 走査する関節が無い（固定の関節だけ）
        let reason = "no joint with a range to sweep";
        out.tables.push(variant(
            empty_table(ctx, ReportItem::Joints, None, caption, reason),
            VARIANT_MASS,
        ));
        note_unavailable(out, ReportItem::Joints, None, reason);
        return Ok(());
    }
    let col = |text: Text, align| Column {
        header: t(ctx.lang, text).to_owned(),
        unit: None,
        align,
    };
    let mut notes = vec![t(ctx.lang, Text::JointMassNote).to_owned()];
    notes.extend(footer(ctx));
    out.tables.push(Table {
        item: ReportItem::Joints,
        case: None,
        subject: None,
        variant: Some(VARIANT_MASS.to_owned()),
        caption,
        columns: vec![
            col(Text::Item, Align::Left),
            col(Text::JointSmallest, Align::Right),
            col(Text::JointLargest, Align::Right),
        ],
        rows,
        notes,
        unavailable: None,
    });
    Ok(())
}

/// 関節 1 つ分の行（見出しの行と、重心の 3 成分・主慣性モーメント 3 つ・変化の比）。
fn sweep_rows(ctx: &Ctx, s: &MassPropertiesJointSweep) -> Vec<Row> {
    let travel = format!(
        "{} .. {}",
        display(s.travel_min.value(), "Angle"),
        display(s.travel_max.value(), "Angle")
    );
    let heading = tr(
        ctx.lang,
        Text::JointSwept,
        &[
            &format!("{} ({travel})", part_name(ctx, &s.id)),
            &s.samples.to_string(),
            &display(s.angle_step.value(), "Angle"),
        ],
    );
    let mut rows = vec![Row {
        style: RowStyle::Group,
        cells: vec![Cell::text(heading)],
    }];
    for (k, axis) in ["x", "y", "z"].into_iter().enumerate() {
        let (lo, hi) = component(&s.center_of_mass, k);
        rows.push(range_row(
            tr(ctx.lang, Text::JointCentreOfMass, &[axis]),
            display(lo, "Length"),
            display(hi, "Length"),
        ));
    }
    for k in 0..3 {
        let (lo, hi) = component(&s.principal_moments, k);
        rows.push(range_row(
            tr(
                ctx.lang,
                Text::JointPrincipalMoment,
                &[&(k + 1).to_string()],
            ),
            display(lo, "MomentOfInertia"),
            display(hi, "MomentOfInertia"),
        ));
    }
    rows.push(range_row(
        t(ctx.lang, Text::JointPrincipalChange).to_owned(),
        String::new(),
        super::column::percent_number(s.principal_change.value()) + " %",
    ));
    rows
}

/// 複数の関節を同時に動かした範囲の行（見出しの行と、重心の 3 成分・機体の軸まわりの慣性モーメント）。
fn combination_rows(ctx: &Ctx, c: &MassPropertiesCombination) -> Vec<Row> {
    let names: Vec<String> = c.joints.iter().map(|id| part_name(ctx, id)).collect();
    let heading = tr(
        ctx.lang,
        Text::JointsCombined,
        &[
            &names.join(", "),
            &c.samples.to_string(),
            &display(c.angle_step.value(), "Angle"),
        ],
    );
    let mut rows = vec![Row {
        style: RowStyle::Group,
        cells: vec![Cell::text(heading)],
    }];
    for (label, range, dimension) in [
        (Text::JointCentreOfMass, &c.center_of_mass, "Length"),
        (Text::JointInertia, &c.inertia_diagonal, "MomentOfInertia"),
    ] {
        let (lo, hi) = (range.min, range.max);
        for (axis, lo, hi) in [("x", lo.x, hi.x), ("y", lo.y, hi.y), ("z", lo.z, hi.z)] {
            rows.push(range_row(
                tr(ctx.lang, label, &[axis]),
                display(lo, dimension),
                display(hi, dimension),
            ));
        }
    }
    rows
}

/// 量の名前と、最小・最大の行。
fn range_row(label: String, lo: String, hi: String) -> Row {
    Row {
        style: RowStyle::Body,
        cells: vec![Cell::text(label), Cell::text(lo), Cell::text(hi)],
    }
}

/// 包絡線の k 番目の成分の最小と最大。
fn component(e: &MassPropertiesEnvelope, k: usize) -> (f64, f64) {
    let (lo, hi) = (e.min, e.max);
    ([lo.x, lo.y, lo.z][k], [hi.x, hi.y, hi.z][k])
}
