//! 関節の表（`joints`）。定義の表（部品・軸・則・向ける方向か固定角・可動範囲・この軌道で使う角度）はケースごと、
//! 可動範囲での重心と主慣性モーメントの範囲の表はケースによらない 1 つ。
//! 定義は設計の `[joint]`（書かれた文字列）、使う角度は `power.orbit_generation` の `joint_angles`、範囲は
//! `structure.mass_properties` の `joint_sweeps` の型付きの出力をそのまま使う（ここで物理は再計算しない）。
//! 関節が 1 つも無い設計は、既定の項目に入らない（`has_joints`）。明示して頼まれたときは「算出できません」の注記つきで出す。

use super::column::display;
use super::common::{
    Counted, effective, empty_table, footer, note_unavailable, part_name, remember_case, run,
};
use super::{Ctx, Out};
use crate::dto::{JointView, ReportItem};
use crate::error::Result;
use crate::query::pose::joint_view;
use fune_model::design::JointLaw;
use fune_report::labels::{Text, t, tr};
use fune_report::model::{Align, Cell, Column, Row, RowStyle, Table};
use sat_analysis::power::orbit_generation::{OrbitGeneration, OrbitGenerationOutput};
use sat_analysis::structure::mass_properties::{
    MassProperties, MassPropertiesEnvelope, MassPropertiesJointSweep,
};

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
    ctx.snapshot()
        .design
        .parts
        .iter()
        .filter_map(|(id, p)| p.joint.as_ref().map(|j| (id.to_string(), joint_view(j))))
        .collect()
}

/// 定義の表（ケース 1 つ分）。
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
        return Ok(());
    }
    // 使う角度は電源の解析（そのケースの姿勢則）から。数えられないときも、定義の表は出す（使う角度の欄は「-」）
    let used = match run.counted()? {
        Counted::Yes { output, .. } => Some(output),
        Counted::No(_) => None,
    };
    let rows = joints
        .iter()
        .map(|(id, j)| definition_row(ctx, id, j, used))
        .collect();
    let mut notes = vec![t(ctx.lang, Text::JointsNote).to_owned()];
    notes.extend(footer(ctx));
    out.tables.push(Table {
        item: ReportItem::Joints,
        case,
        subject: None,
        variant: Some(VARIANT_JOINTS.to_owned()),
        caption,
        columns: definition_columns(ctx),
        rows,
        notes,
        unavailable: None,
    });
    Ok(())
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
    let law = match j.law {
        JointLaw::SunTracking => Text::JointLawSunTracking,
        JointLaw::Fixed => Text::JointLawFixed,
    };
    let target = match j.law {
        JointLaw::SunTracking => j.track.clone().unwrap_or_default(),
        // 角度を省いた固定の関節の既定値（0）はモデルの解決（`ResolvedJoint.angle`）が持つ。ここでは書かない
        JointLaw::Fixed => j.angle.clone().unwrap_or_else(|| {
            // 解決した関節が見つからなければ、数を作らずに未算出の印にする
            ctx.snapshot()
                .resolved
                .parts
                .get(id)
                .and_then(|p| p.joint.as_ref())
                .and_then(|j| j.angle)
                .map_or_else(|| "-".to_owned(), |angle| display(angle, "Angle"))
        }),
    };
    let range = j
        .range
        .clone()
        .unwrap_or_else(|| t(ctx.lang, Text::JointFree).to_owned());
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
            Cell::text(t(ctx.lang, law)),
            Cell::text(target),
            Cell::text(range),
            Cell::text(used_text),
        ],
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
    let row = |label: String, lo: String, hi: String| Row {
        style: RowStyle::Body,
        cells: vec![Cell::text(label), Cell::text(lo), Cell::text(hi)],
    };
    for (k, axis) in ["x", "y", "z"].into_iter().enumerate() {
        let (lo, hi) = component(&s.center_of_mass, k);
        rows.push(row(
            tr(ctx.lang, Text::JointCentreOfMass, &[axis]),
            display(lo, "Length"),
            display(hi, "Length"),
        ));
    }
    for k in 0..3 {
        let (lo, hi) = component(&s.principal_moments, k);
        rows.push(row(
            tr(
                ctx.lang,
                Text::JointPrincipalMoment,
                &[&(k + 1).to_string()],
            ),
            display(lo, "MomentOfInertia"),
            display(hi, "MomentOfInertia"),
        ));
    }
    rows.push(row(
        t(ctx.lang, Text::JointPrincipalChange).to_owned(),
        String::new(),
        super::column::percent_number(s.principal_change.value()) + " %",
    ));
    rows
}

/// 包絡線の k 番目の成分の最小と最大。
fn component(e: &MassPropertiesEnvelope, k: usize) -> (f64, f64) {
    let (lo, hi) = (e.min, e.max);
    ([lo.x, lo.y, lo.z][k], [hi.x, hi.y, hi.z][k])
}
