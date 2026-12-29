//! 凡例（系列の線の見本・許容範囲の破線・影の見本）。幅に収まるよう行に詰める。

use crate::palette;
use crate::spec::Chart;
use crate::svg::{LEFT, RIGHT, WIDTH, esc, num};
use std::fmt::Write;

pub(crate) const FONT: f64 = 11.0;
pub(crate) const ROW: f64 = 16.0;

/// 凡例の 1 項目。
pub(crate) struct Entry {
    sample: Sample,
    text: String,
}

enum Sample {
    Line(&'static str, &'static str),
    Limit,
    Shade,
    /// 線の下に敷く影の帯
    Band,
}

pub(crate) fn entries(chart: &Chart) -> Vec<Entry> {
    // 同じ名前の系列は段をまたいでも 1 度だけ載せる（凡例の線は最初の段の型）
    let mut out: Vec<Entry> = Vec::new();
    let mut k = 0;
    for panel in &chart.panels {
        for s in &panel.series {
            k += 1;
            if !out
                .iter()
                .any(|e| matches!(e.sample, Sample::Line(..)) && e.text == s.label)
            {
                let (c, d) = palette::series_style(k - 1);
                out.push(Entry {
                    sample: Sample::Line(c, d),
                    text: s.label.clone(),
                });
            }
        }
        for l in &panel.limits {
            out.push(Entry {
                sample: Sample::Limit,
                text: l.label.clone(),
            });
        }
    }
    if !chart.shade.is_empty() {
        out.push(Entry {
            sample: Sample::Shade,
            text: chart.shade_label.clone(),
        });
    }
    out
}

/// 層の線（順に色と型が決まる）と、影の帯の凡例。
pub(crate) fn of_lines(labels: &[&str], band: Option<&str>) -> Vec<Entry> {
    let lines = labels.iter().enumerate().map(|(i, label)| {
        let (color, dash) = palette::series_style(i);
        Entry {
            sample: Sample::Line(color, dash),
            text: (*label).to_owned(),
        }
    });
    let band = band.map(|text| Entry {
        sample: Sample::Band,
        text: text.to_owned(),
    });
    lines.chain(band).collect()
}

const TEXT_OFFSET: f64 = 28.0;
const GAP: f64 = 14.0;

fn char_width(c: char) -> f64 {
    if c.is_ascii() { FONT * 0.56 } else { FONT }
}

/// 凡例の行に置く文字列。折り返しの続きには見本を付けない。
pub(crate) struct Segment<'a> {
    x: f64,
    sample: Option<&'a Sample>,
    text: &'a str,
}

fn wrapped_label(text: &str, width: f64) -> Vec<(&str, f64)> {
    // 長いラベルは幅の広い欧文文字も入るよう、折り返しでは 1 文字を 1 em と見積もる。
    if FONT * text.chars().count() as f64 <= width {
        return vec![(text, text.chars().map(char_width).sum())];
    }
    let max_chars = (width / FONT) as usize;
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some((limit, _)) = rest.char_indices().nth(max_chars) {
        let end = rest[..limit]
            .char_indices()
            .rfind(|&(index, ch)| index > 0 && ch.is_whitespace())
            .map_or(limit, |(index, ch)| index + ch.len_utf8());
        let (line, next) = rest.split_at(end);
        parts.push((line, FONT * line.chars().count() as f64));
        rest = next;
    }
    parts.push((rest, FONT * rest.chars().count() as f64));
    parts
}

/// 凡例を行に詰める。幅を超えるラベルは空白か文字の境界で折り返す。
pub(crate) fn rows(entries: &[Entry]) -> Vec<Vec<Segment<'_>>> {
    let mut rows: Vec<Vec<Segment<'_>>> = Vec::new();
    let mut x = LEFT;
    let available = WIDTH - RIGHT - LEFT - TEXT_OFFSET - GAP;
    for entry in entries {
        for (index, (text, width)) in wrapped_label(&entry.text, available)
            .into_iter()
            .enumerate()
        {
            let width = TEXT_OFFSET + width + GAP;
            if rows.is_empty() || index > 0 || x + width > WIDTH - RIGHT {
                rows.push(Vec::new());
                x = LEFT;
            }
            if let Some(row) = rows.last_mut() {
                row.push(Segment {
                    x,
                    sample: (index == 0).then_some(&entry.sample),
                    text,
                });
            }
            x += width;
        }
    }
    rows
}

pub(crate) fn draw(s: &mut String, rows: &[Vec<Segment<'_>>], top: f64) {
    for (r, row) in rows.iter().enumerate() {
        let y = top + r as f64 * ROW + 8.0;
        for &Segment { x, sample, text } in row {
            draw_sample(s, sample, x, y);
            let _ = writeln!(
                s,
                "<text x=\"{}\" y=\"{}\">{}</text>",
                num(x + TEXT_OFFSET),
                num(y + 4.0),
                esc(text)
            );
        }
    }
}

fn draw_sample(s: &mut String, sample: Option<&Sample>, x: f64, y: f64) {
    match sample {
        Some(Sample::Line(color, dash)) => {
            let dash = if dash.is_empty() {
                String::new()
            } else {
                format!(" stroke-dasharray=\"{dash}\"")
            };
            let _ = writeln!(
                s,
                "<line x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{color}\" stroke-width=\"1.6\"{dash}/>",
                num(x),
                num(x + 22.0),
                y = num(y)
            );
        }
        Some(Sample::Limit) => {
            let _ = writeln!(
                s,
                "<line x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{}\" stroke-width=\"1\" stroke-dasharray=\"5 3\"/>",
                num(x),
                num(x + 22.0),
                palette::LIMIT,
                y = num(y)
            );
        }
        Some(Sample::Shade) => {
            let _ = writeln!(
                s,
                "<rect x=\"{}\" y=\"{}\" width=\"22\" height=\"9\" fill=\"{}\" stroke=\"{}\" stroke-width=\"0.5\"/>",
                num(x),
                num(y - 4.5),
                palette::SHADE,
                palette::AXIS
            );
        }
        Some(Sample::Band) => {
            let _ = writeln!(
                s,
                "<line x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{}\" stroke-width=\"6\"/>",
                num(x),
                num(x + 22.0),
                palette::BAND,
                y = num(y)
            );
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{Limit, Panel, Series};

    #[test]
    fn limit_label_does_not_hide_a_series() {
        let chart = Chart {
            x_label: String::new(),
            panels: vec![
                Panel {
                    y_label: String::new(),
                    series: Vec::new(),
                    limits: vec![Limit {
                        label: "Shared".into(),
                        lo: Some(0.0),
                        hi: None,
                    }],
                },
                Panel {
                    y_label: String::new(),
                    series: vec![Series {
                        label: "Shared".into(),
                        x: vec![0.0],
                        y: vec![0.0],
                    }],
                    limits: Vec::new(),
                },
            ],
            shade: Vec::new(),
            shade_label: String::new(),
        };
        let legend = entries(&chart);
        assert!(legend.iter().any(|e| matches!(e.sample, Sample::Line(..))));
        assert!(legend.iter().any(|e| matches!(e.sample, Sample::Limit)));
    }

    #[test]
    fn wide_ascii_letters_fit_within_each_legend_row() {
        let entry = Entry {
            sample: Sample::Limit,
            text: "W".repeat(60),
        };
        let rows = rows(std::slice::from_ref(&entry));
        assert!(rows.len() > 1);
        for segment in rows.iter().flatten() {
            assert!(segment.x + TEXT_OFFSET + FONT * segment.text.len() as f64 <= WIDTH - RIGHT);
        }
    }

    #[test]
    fn legend_wrap_keeps_a_numeric_limit_together() {
        let entry = Entry {
            sample: Sample::Limit,
            text: format!("{} -20.0", "W".repeat(44)),
        };
        let rows = rows(std::slice::from_ref(&entry));
        assert!(rows.iter().flatten().any(|segment| segment.text == "-20.0"));
    }

    #[test]
    fn long_legend_label_wraps() {
        let entry = Entry {
            sample: Sample::Limit,
            text: "許容範囲".repeat(50),
        };
        let mut svg = String::new();
        let rows = rows(std::slice::from_ref(&entry));
        draw(&mut svg, &rows, 0.0);
        assert!(!svg.contains(&entry.text));
        assert!(rows.len() > 1);
        assert_eq!(svg.matches('許').count(), 50);
    }
}
