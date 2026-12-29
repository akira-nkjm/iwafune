//! 平面の図の SVG（軌道の図・地上軌跡の地図）。横と縦が同じ縮尺の窓に、背景の細い線・中心の天体・層ごとの線・影の帯・
//! 名前つきの印を描く。座標の意味（投影・地図）は呼び出し側が決め、ここは並べるだけ。
//! [`crate::chart`] と同じく、同じ入力なら同じバイト列になる。

use crate::legend::{self, FONT};
use crate::palette;
use crate::svg::{FAMILY, LEFT, RIGHT, WIDTH, esc, num};
use std::fmt::Write;

/// 平面の点。
pub type Pt = [f64; 2];

/// 1 つの層（フェーズ 1 つの軌道・地上軌跡）。色と線の型は層の順に決まる。
#[derive(Debug, Clone, Default)]
pub struct Layer {
    pub label: String,
    pub lines: Vec<Vec<Pt>>,
    /// 天体に隠れている部分（淡い点線）
    pub hidden: Vec<Vec<Pt>>,
    /// 影の帯（蝕の区間。線の下に太く敷く）
    pub shade: Vec<Vec<Pt>>,
}

/// 名前つきの印。
#[derive(Debug, Clone)]
pub struct Mark {
    pub name: String,
    pub at: Pt,
}

/// 原点の天体（円）。
#[derive(Debug, Clone)]
pub struct Body {
    pub name: String,
    pub radius: f64,
}

/// 図の縁に書く尺度。
#[derive(Debug, Clone)]
pub enum Ruler {
    /// 縦横の軸の目盛り（`step` ごと。地図の経度・緯度）
    Axes {
        x_label: String,
        y_label: String,
        step: f64,
    },
    /// 長さの目印の棒（長さと、その文字）
    Bar { length: f64, label: String },
}

/// 図全体。
#[derive(Debug, Clone)]
pub struct Plot {
    /// 描く範囲（最小の角と最大の角）
    pub min: Pt,
    pub max: Pt,
    /// 背景の細い線（海岸線・天体の球面の格子線）
    pub outline: Vec<Vec<Pt>>,
    /// 破線の輪（惑星の軌道）
    pub rings: Vec<Vec<Pt>>,
    pub body: Option<Body>,
    pub layers: Vec<Layer>,
    pub marks: Vec<Mark>,
    pub ruler: Ruler,
    /// 影の凡例の文字（影が無ければ使わない）
    pub shade_label: String,
}

const TOP: f64 = 10.0;
/// 縦に長い範囲でも、図の高さをここで止める（横に余白を取る）。
const MAX_PLOT_H: f64 = 440.0;
const AXIS_BLOCK: f64 = 40.0;
const BAR_BLOCK: f64 = 12.0;
/// 小さすぎて見えない天体の、図での半径の下限。
const MIN_BODY: f64 = 3.0;

/// 図の座標への変換（縮尺は横と縦で同じ）。
struct Frame {
    x0: f64,
    x1: f64,
    height: f64,
    k: f64,
    centre: Pt,
}

impl Frame {
    fn new(plot: &Plot) -> Self {
        // 軸の目盛りが無い図は、左の余白を要らない
        let x0 = match plot.ruler {
            Ruler::Axes { .. } => LEFT,
            Ruler::Bar { .. } => RIGHT,
        };
        let x1 = WIDTH - RIGHT;
        let (w, h) = (
            (plot.max[0] - plot.min[0]).max(f64::MIN_POSITIVE),
            (plot.max[1] - plot.min[1]).max(f64::MIN_POSITIVE),
        );
        let k = ((x1 - x0) / w).min(MAX_PLOT_H / h);
        Self {
            x0,
            x1,
            height: h * k,
            k,
            centre: [
                (plot.min[0] + plot.max[0]) / 2.0,
                (plot.min[1] + plot.max[1]) / 2.0,
            ],
        }
    }

    fn px(&self, x: f64) -> f64 {
        (self.x0 + self.x1) / 2.0 + (x - self.centre[0]) * self.k
    }

    fn py(&self, y: f64) -> f64 {
        TOP + self.height / 2.0 - (y - self.centre[1]) * self.k
    }

    fn points(&self, line: &[Pt]) -> String {
        line.iter()
            .filter(|p| p[0].is_finite() && p[1].is_finite())
            .map(|p| format!("{},{}", num(self.px(p[0])), num(self.py(p[1]))))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// SVG の文字列を作る。
pub fn render(plot: &Plot) -> String {
    let f = Frame::new(plot);
    let labels: Vec<&str> = plot.layers.iter().map(|l| l.label.as_str()).collect();
    let shaded = plot.layers.iter().any(|l| !l.shade.is_empty());
    let entries = legend::of_lines(&labels, shaded.then_some(plot.shade_label.as_str()));
    let rows = legend::rows(&entries);
    let below = match plot.ruler {
        Ruler::Axes { .. } => AXIS_BLOCK,
        Ruler::Bar { .. } => BAR_BLOCK,
    };
    let height = TOP + f.height + below + rows.len() as f64 * legend::ROW + 6.0;
    let mut s = String::new();
    let _ = write!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" font-family=\"{FAMILY}\" font-size=\"{FONT}\" fill=\"{t}\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#FFFFFF\"/>\n<clipPath id=\"c\"><rect x=\"{x}\" y=\"{y}\" width=\"{pw}\" height=\"{ph}\"/></clipPath>\n",
        w = num(WIDTH),
        h = num(height),
        t = palette::TEXT,
        x = num(f.x0),
        y = num(TOP),
        pw = num(f.x1 - f.x0),
        ph = num(f.height),
    );
    if let Ruler::Axes {
        x_label,
        y_label,
        step,
    } = &plot.ruler
    {
        draw_axes(&mut s, &f, plot, (x_label, y_label), *step);
    }
    let _ = writeln!(s, "<g clip-path=\"url(#c)\" fill=\"none\">");
    draw_background(&mut s, &f, plot);
    draw_layers(&mut s, &f, &plot.layers);
    s.push_str("</g>\n");
    draw_names(&mut s, &f, plot);
    let _ = writeln!(
        s,
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"0.8\"/>",
        num(f.x0),
        num(TOP),
        num(f.x1 - f.x0),
        num(f.height),
        palette::AXIS
    );
    if let Ruler::Bar { length, label } = &plot.ruler {
        draw_bar(&mut s, &f, *length, label);
    }
    legend::draw(&mut s, &rows, TOP + f.height + below);
    s.push_str("</svg>\n");
    s
}

fn polyline(s: &mut String, f: &Frame, line: &[Pt], style: &str) {
    if line.len() > 1 {
        let _ = writeln!(s, "<polyline {style} points=\"{}\"/>", f.points(line));
    }
}

fn draw_background(s: &mut String, f: &Frame, plot: &Plot) {
    if let Some(b) = &plot.body {
        let _ = writeln!(
            s,
            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"0.8\"/>",
            num(f.px(0.0)),
            num(f.py(0.0)),
            num((b.radius * f.k).max(MIN_BODY)),
            palette::BODY,
            palette::AXIS
        );
    }
    let outline = format!("stroke=\"{}\" stroke-width=\"0.6\"", palette::OUTLINE);
    for line in &plot.outline {
        polyline(s, f, line, &outline);
    }
    let ring = format!(
        "stroke=\"{}\" stroke-width=\"0.7\" stroke-dasharray=\"4 3\"",
        palette::OUTLINE
    );
    for line in &plot.rings {
        polyline(s, f, line, &ring);
    }
}

fn draw_layers(s: &mut String, f: &Frame, layers: &[Layer]) {
    // 影の帯は、どの層の線よりも下に敷く
    let shade = format!("stroke=\"{}\" stroke-width=\"6\"", palette::BAND);
    for line in layers.iter().flat_map(|l| &l.shade) {
        polyline(s, f, line, &shade);
    }
    for (i, layer) in layers.iter().enumerate() {
        let (color, dash) = palette::series_style(i);
        let hidden = format!(
            "stroke=\"{color}\" stroke-width=\"0.8\" stroke-dasharray=\"1.5 2.5\" stroke-opacity=\"0.6\""
        );
        for line in &layer.hidden {
            polyline(s, f, line, &hidden);
        }
        let dash = if dash.is_empty() {
            String::new()
        } else {
            format!(" stroke-dasharray=\"{dash}\"")
        };
        let style =
            format!("stroke=\"{color}\" stroke-width=\"1.4\" stroke-linejoin=\"round\"{dash}");
        for line in &layer.lines {
            polyline(s, f, line, &style);
        }
    }
}

/// 天体と印の名前（右の縁に近いものは左へ書く）。
fn draw_names(s: &mut String, f: &Frame, plot: &Plot) {
    for m in &plot.marks {
        let (x, y) = (f.px(m.at[0]), f.py(m.at[1]));
        let _ = writeln!(
            s,
            "<path d=\"M{} {}l3.5 3.5l-3.5 3.5l-3.5 -3.5Z\" fill=\"{}\"/>",
            num(x),
            num(y - 3.5),
            palette::TEXT
        );
        let left = x > f.x0 + (f.x1 - f.x0) * 0.7;
        text(
            s,
            if left { x - 7.0 } else { x + 7.0 },
            y + 4.0,
            if left { "end" } else { "start" },
            &m.name,
        );
    }
    if let Some(b) = &plot.body {
        let r = (b.radius * f.k).max(MIN_BODY);
        // 大きく描ける天体は中に、点にしか見えない天体は脇に書く
        if r > 30.0 {
            text(s, f.px(0.0), f.py(0.0) + 4.0, "middle", &b.name);
        } else {
            text(s, f.px(0.0) + r + 4.0, f.py(0.0) - 4.0, "start", &b.name);
        }
    }
}

fn text(s: &mut String, x: f64, y: f64, anchor: &str, body: &str) {
    // 線に重なっても読めるよう、白い縁を付ける
    let _ = writeln!(
        s,
        "<text x=\"{}\" y=\"{}\" text-anchor=\"{anchor}\" stroke=\"#FFFFFF\" stroke-width=\"3\" paint-order=\"stroke\">{}</text>",
        num(x),
        num(y),
        esc(body)
    );
}

/// 軸の目盛りと格子線（`step` の倍数。範囲の端を含む）。
fn draw_axes(s: &mut String, f: &Frame, plot: &Plot, labels: (&str, &str), step: f64) {
    let ticks = |lo: f64, hi: f64| {
        let first = (lo / step).ceil() as i64;
        let last = (hi / step).floor() as i64;
        (first..=last).map(move |i| i as f64 * step)
    };
    let (top, bottom) = (TOP, TOP + f.height);
    for v in ticks(plot.min[0], plot.max[0]) {
        let _ = writeln!(
            s,
            "<line x1=\"{x}\" y1=\"{}\" x2=\"{x}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"0.5\"/>\n<text x=\"{x}\" y=\"{}\" text-anchor=\"middle\">{}</text>",
            num(top),
            num(bottom),
            palette::GRID,
            num(bottom + 14.0),
            num(v),
            x = num(f.px(v)),
        );
    }
    for v in ticks(plot.min[1], plot.max[1]) {
        let _ = writeln!(
            s,
            "<line x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{}\" stroke-width=\"0.5\"/>\n<text x=\"{}\" y=\"{}\" text-anchor=\"end\">{}</text>",
            num(f.x0),
            num(f.x1),
            palette::GRID,
            num(f.x0 - 5.0),
            num(f.py(v) + 4.0),
            num(v),
            y = num(f.py(v)),
        );
    }
    let cy = num((top + bottom) / 2.0);
    let _ = writeln!(
        s,
        "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>\n<text transform=\"rotate(-90 13 {cy})\" x=\"13\" y=\"{cy}\" text-anchor=\"middle\">{}</text>",
        num((f.x0 + f.x1) / 2.0),
        num(bottom + 30.0),
        esc(labels.0),
        esc(labels.1)
    );
}

/// 左下の、長さの目印の棒。
fn draw_bar(s: &mut String, f: &Frame, length: f64, label: &str) {
    let (x, y) = (f.x0 + 12.0, TOP + f.height - 12.0);
    let _ = writeln!(
        s,
        "<path d=\"M{x} {a}V{b}M{x} {y}H{e}M{e} {a}V{b}\" stroke=\"{}\" stroke-width=\"1.2\" fill=\"none\"/>",
        palette::AXIS,
        x = num(x),
        y = num(y),
        a = num(y - 3.0),
        b = num(y + 3.0),
        e = num(x + length * f.k),
    );
    text(s, x, y - 7.0, "start", label);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Plot {
        Plot {
            min: [-200.0, -100.0],
            max: [200.0, 100.0],
            outline: vec![vec![[0.0, 0.0], [10.0, 10.0]]],
            rings: Vec::new(),
            body: Some(Body {
                name: "Earth".into(),
                radius: 1.0,
            }),
            layers: vec![Layer {
                label: "A <b>".into(),
                lines: vec![vec![[-200.0, 0.0], [200.0, 100.0], [f64::NAN, 0.0]]],
                hidden: vec![vec![[0.0, 0.0], [1.0, 1.0]]],
                shade: vec![vec![[0.0, 50.0], [10.0, 50.0]]],
            }],
            marks: vec![Mark {
                name: "GS".into(),
                at: [190.0, 0.0],
            }],
            ruler: Ruler::Bar {
                length: 100.0,
                label: "100 km".into(),
            },
            shade_label: "Eclipse".into(),
        }
    }

    /// 横と縦は同じ縮尺: 幅 400 の範囲は 612（左右の余白 14 を除いた幅）で、縮尺 1.53、高さは 200 × 1.53 = 306。
    #[test]
    fn both_axes_share_one_scale() {
        let svg = render(&sample());
        assert_eq!(svg, render(&sample()));
        // (-200, 0) → (14, 10 + 153)、(200, 100) → (626, 10)
        assert!(svg.contains("points=\"14,163 626,10\""), "{svg}");
        // 100 km の棒は 153 の長さ（26 から 179）
        assert!(svg.contains("H179"), "{svg}");
        assert!(svg.contains("A &lt;b&gt;") && svg.contains("Eclipse"));
        assert!(!svg.contains("NaN"));
        // 右の縁に近い印の名前は左へ
        assert!(svg.contains("text-anchor=\"end\" stroke=\"#FFFFFF\""));
    }

    /// 縦に長い範囲は、高さの上限に合わせて縮め、横の中央に置く。
    #[test]
    fn a_tall_range_is_limited_in_height() {
        let mut plot = sample();
        (plot.min, plot.max) = ([-1.0, -10.0], [1.0, 10.0]);
        let f = Frame::new(&plot);
        assert_eq!(f.height, MAX_PLOT_H);
        assert_eq!(f.px(0.0), WIDTH / 2.0);
    }

    #[test]
    fn map_ticks_include_both_ends() {
        let mut plot = sample();
        (plot.min, plot.max) = ([-180.0, -90.0], [180.0, 90.0]);
        plot.ruler = Ruler::Axes {
            x_label: "Longitude".into(),
            y_label: "Latitude".into(),
            step: 30.0,
        };
        let svg = render(&plot);
        for t in [">-180<", ">180<", ">-90<", ">90<", ">0<"] {
            assert!(svg.contains(t), "{t}");
        }
    }
}
