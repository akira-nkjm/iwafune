//! 電源のチャンネルの割り当て表（`power-channels`）。分配器 1 台につき 1 つの表で、出力チャンネルごとに 1 行。
//! つながりは設計から（`query::power_channels`）、消費電力は `power.mode_load` の計算から（`mode_load::group_loads`）取る。
//! 消費電力が数えられない設計でも、割り当ての表は出す（電力の欄は「-」）。

use super::column::{label_of, number_in, pick_unit_largest};
use super::common::{Counted, empty_table, footer, note_unavailable, part_name, run};
use super::{Ctx, Out};
use crate::dto::ReportItem;
use crate::error::{Result, ServiceError};
use crate::query::power_channels::{Feed, PowerUnit, power_units};
use fune_model::design::Net;
use fune_model::display_name::name_with_id;
use fune_model::role::Role;
use fune_report::labels::{Text, t, tr};
use fune_report::model::{Align, Cell, Column, Row, RowStyle, Table};
use sat_analysis::power::mode_load::{GroupLoad, ModeLoad, group_loads};
use std::collections::BTreeSet;

const ITEM: ReportItem = ReportItem::PowerChannels;

/// 設計に電源の分配器があるか（既定の項目に入れるかどうか）。
pub(super) fn has_units(ctx: &Ctx) -> bool {
    !units(ctx).is_empty()
}

fn units(ctx: &Ctx) -> Vec<PowerUnit<'_>> {
    let s = ctx.snapshot();
    power_units(&s.design, &s.resolved)
}

pub(super) fn build(ctx: &Ctx, out: &mut Out) -> Result<()> {
    let units = units(ctx);
    if units.is_empty() {
        let reason = "the design has no power unit with an output channel";
        let caption = t(ctx.lang, Text::ChannelsCaptionNone).to_owned();
        out.tables
            .push(empty_table(ctx, ITEM, None, caption, reason));
        note_unavailable(out, ITEM, None, reason);
        return Ok(());
    }
    let run = run::<ModeLoad>(ctx, None)?;
    let input = match run.counted()? {
        Counted::Yes { input, .. } => Ok(input),
        Counted::No(reason) => Err(reason),
    };
    let groups: Vec<Vec<BTreeSet<String>>> = units
        .iter()
        .map(|unit| {
            let feeds = unit.channels.iter().map(|c| c.feed.as_ref());
            feeds
                .map(|f| f.map(|f| loads(ctx, f)).unwrap_or_default())
                .collect()
        })
        .collect();
    for (i, unit) in units.iter().enumerate() {
        let power = match &input {
            Ok(input) => Ok(group_loads(input, &groups[i])
                .map_err(|e| ServiceError::Internal(e.to_string()))?),
            Err(reason) => Err(reason.as_str()),
        };
        out.tables
            .push(table(ctx, unit, &shared(&units, &groups, i), power));
    }
    if let Err(reason) = &input {
        note_unavailable(out, ITEM, None, reason);
    }
    Ok(())
}

/// チャンネルの負荷に数える部品（直接つながる部品とその先。電池は負荷ではないので除く）。
fn loads(ctx: &Ctx, feed: &Feed) -> BTreeSet<String> {
    let parts = &ctx.snapshot().resolved.parts;
    feed.parts
        .iter()
        .chain(&feed.downstream)
        .filter(|id| parts.get(**id).and_then(|p| p.role) != Some(Role::Battery))
        .map(|id| (*id).to_owned())
        .collect()
}

/// 分配器 1 台の表。`shared` は、ほかのチャンネルでも全量を数えている部品。
fn table(
    ctx: &Ctx,
    unit: &PowerUnit,
    shared: &BTreeSet<&str>,
    power: std::result::Result<Vec<GroupLoad>, &str>,
) -> Table {
    let counted = power.as_deref().unwrap_or_default();
    let watts = pick_unit_largest(
        "Power",
        counted.iter().filter_map(|l| l.peak).map(|q| q.value()),
    );
    let rows = unit
        .channels
        .iter()
        .enumerate()
        .map(|(i, c)| Row {
            style: RowStyle::Body,
            cells: match &c.feed {
                Some(feed) => feed_cells(ctx, c.port, feed, counted.get(i), &watts),
                None => free_cells(ctx, c.port),
            },
        })
        .collect();
    Table {
        item: ITEM,
        case: None,
        subject: Some(unit.part.to_owned()),
        variant: None,
        caption: tr(
            ctx.lang,
            Text::ChannelsCaption,
            &[&part_name(ctx, unit.part)],
        ),
        columns: columns(ctx, &watts),
        rows,
        notes: notes(ctx, unit, shared, &power),
        unavailable: None,
    }
}

fn columns(ctx: &Ctx, watts: &str) -> Vec<Column> {
    let col = |text: Text, unit: Option<String>, align| Column {
        header: t(ctx.lang, text).to_owned(),
        unit,
        align,
    };
    vec![
        col(Text::Channel, None, Align::Left),
        col(Text::Voltage, None, Align::Left),
        col(Text::ConnectedTo, None, Align::Left),
        col(Text::NominalPower, Some(label_of(watts)), Align::Right),
        col(Text::MaximumPower, Some(label_of(watts)), Align::Right),
        col(Text::Remarks, None, Align::Left),
    ]
}

fn feed_cells(
    ctx: &Ctx,
    port: &str,
    feed: &Feed,
    load: Option<&GroupLoad>,
    watts: &str,
) -> Vec<Cell> {
    let power = |q: Option<f64>| q.map_or_else(|| Cell::text("-"), |v| number_in(v, watts));
    vec![
        Cell::text(port),
        voltage_cell(ctx, feed.net, feed.regulated),
        connected_cell(ctx, feed),
        power(load.and_then(|l| l.nominal).map(|q| q.value())),
        power(load.and_then(|l| l.peak).map(|q| q.value())),
        Cell::text(feed.net.note.clone().unwrap_or_default()),
    ]
}

/// 空きのチャンネルの行（ネットが無いので、電圧も補足も決まらない）。
fn free_cells(ctx: &Ctx, port: &str) -> Vec<Cell> {
    vec![
        Cell::text(port),
        Cell::empty(),
        Cell::text(t(ctx.lang, Text::ChannelFree)),
        Cell::empty(),
        Cell::empty(),
        Cell::empty(),
    ]
}

/// レール電圧（書かれたまま）と、安定化・非安定化。
fn voltage_cell(ctx: &Ctx, net: &Net, regulated: bool) -> Cell {
    let kind = if regulated {
        Text::Regulated
    } else {
        Text::Unregulated
    };
    let rail = net
        .rail
        .as_ref()
        .map(|q| crate::query::values::authored_quantity(q, Some("Voltage")));
    let mut cell = match rail {
        Some(q) => Cell::number(q.display.clone(), q.si),
        None => Cell::text("-"),
    };
    cell.detail = Some(t(ctx.lang, kind).to_owned());
    cell
}

/// 直接つながる部品（同じ名前の部品は 1 行にまとめて ID を並べる。員数が 2 以上なら添える）と、その先の部品の ID。
fn connected_cell(ctx: &Ctx, feed: &Feed) -> Cell {
    if feed.parts.is_empty() {
        return Cell::text(t(ctx.lang, Text::ChannelNoLoad));
    }
    let parts = &ctx.snapshot().resolved.parts;
    let mut lines: Vec<(Option<&str>, Vec<String>)> = Vec::new();
    for id in &feed.parts {
        let part = parts.get(*id);
        let label = part
            .and_then(|p| p.label.as_deref())
            .filter(|l| !l.is_empty());
        let id = match part.map_or(1, |p| p.count_or_one()) {
            1 => (*id).to_owned(),
            n => format!("{id} ×{n}"),
        };
        match lines.iter_mut().find(|(l, _)| *l == label) {
            Some((_, ids)) => ids.push(id),
            None => lines.push((label, vec![id])),
        }
    }
    let names: Vec<String> = lines
        .iter()
        .map(|(label, ids)| name_with_id(*label, &ids.join(", ")))
        .collect();
    let mut cell = Cell::text(names.join("\n"));
    if !feed.downstream.is_empty() {
        let ids: Vec<&str> = feed.downstream.iter().copied().collect();
        cell.detail = Some(tr(ctx.lang, Text::ChannelDownstream, &[&ids.join(", ")]));
    }
    cell
}

fn notes(
    ctx: &Ctx,
    unit: &PowerUnit,
    shared: &BTreeSet<&str>,
    power: &std::result::Result<Vec<GroupLoad>, &str>,
) -> Vec<String> {
    let mut notes = Vec::new();
    let mut listed = |text: Text, ids: Vec<&str>| {
        if !ids.is_empty() {
            notes.push(tr(ctx.lang, text, &[&ids.join(", ")]));
        }
    };
    match power {
        Ok(loads) => {
            listed(Text::ChannelsNote, vec![""]);
            let uncounted: BTreeSet<&str> = loads
                .iter()
                .flat_map(|l| &l.uncounted)
                .map(String::as_str)
                .collect();
            listed(Text::ChannelsUncounted, uncounted.into_iter().collect());
            listed(Text::ChannelsShared, shared.iter().copied().collect());
        }
        Err(reason) => listed(Text::ChannelsNoPower, vec![reason]),
    }
    let undecided: Vec<String> = unit.undecided.iter().map(ToString::to_string).collect();
    listed(
        Text::ChannelsUndecided,
        undecided.iter().map(String::as_str).collect(),
    );
    notes.extend(footer(ctx));
    notes
}

/// 分配器 `i` の負荷のうち、ほかのチャンネル（ほかの分配器のものも）の負荷にも入っている部品。
/// どのチャンネルからいくら取るかは設計データに無い。
/// 分配器が縦につながるとき（一方のチャンネルの先にもう一方の分配器がある）は、同じ電力の上流と下流なので数えない。
/// ただし、2 つ以上のチャンネルに直接つながる部品は、そのチャンネルが縦につながっていても数える（上流からも下流からも給電される）。
fn shared<'a>(
    units: &[PowerUnit],
    groups: &'a [Vec<BTreeSet<String>>],
    i: usize,
) -> BTreeSet<&'a str> {
    let feeds = || {
        units
            .iter()
            .flat_map(|u| &u.channels)
            .filter_map(|c| c.feed.as_ref())
    };
    let mut found: BTreeSet<&str> = groups[i]
        .iter()
        .flatten()
        .map(String::as_str)
        .filter(|id| feeds().filter(|f| f.parts.contains(id)).count() > 1)
        .collect();
    for (c, own) in groups[i].iter().enumerate() {
        for (j, others) in groups.iter().enumerate() {
            for (d, other) in others.iter().enumerate() {
                let same = (i, c) == (j, d);
                let in_line =
                    i != j && (own.contains(units[j].part) || other.contains(units[i].part));
                if !same && !in_line {
                    found.extend(own.intersection(other).map(String::as_str));
                }
            }
        }
    }
    found
}
