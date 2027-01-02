//! 日照・蝕に対する時刻の指定: モードの使う時間帯（`when`）・開始の基準（`start`）・並びの基準（`anchor`）と、
//! 最長継続時間の評価でずらす開始の選び方。**開始時刻の候補を決める規則はここだけ**（[`super::duration`] は選ばれた開始を評価する）。
//!
//! 蝕の出入りはサンプルの刻みに丸める（蝕明け = 日陰の次の最初の日照のサンプル、蝕入り = 日照の次の最初の日陰のサンプルの時刻）。
//!
//! 最長継続時間の評価の開始の決め方（[`select_starts`]）:
//! - `start` があれば、その基準の時刻 + オフセットのサンプルだけ（[`DurationTiming::Fixed`]）。
//! - `when` だけなら、窓（最長継続時間の間）がその時間帯にまるごと入る開始の範囲でずらす（[`DurationTiming::Windowed`]）。
//! - どちらも無ければ 1 周の中で開始をサンプルごとにずらして最悪を取る（[`DurationTiming::Unspecified`]）。
//!
//! 指定どおりの開始が作れないとき（蝕が無い・窓が時間帯に収まらない）は、指定を外した探索に戻して `note` に理由を返す。

use crate::spec::quantity_text;
use sat_units::typed::{Qty, Time};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// モードを使う時間帯。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TimeWindow {
    /// 時間帯の指定なし（日照・日陰のどちらにも置ける）
    #[default]
    Any,
    /// 日照中だけ
    Sunlit,
    /// 日陰中（蝕）だけ
    Eclipse,
}

/// 開始の基準にする蝕の出入り。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum EclipseEvent {
    /// 蝕明け（日陰から日照に戻る時刻）
    EclipseExit,
    /// 蝕入り（日照から日陰に入る時刻）
    EclipseEntry,
}

/// 蝕の出入りからの開始の指定（基準の時刻 + `offset`。負なら前）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EventStart {
    pub from: EclipseEvent,
    pub offset: Qty<Time>,
}

impl EventStart {
    /// 蝕の出入り `from` からの開始。`offset` の省略は 0 s（基準の時刻そのもの。**省略時の値はここだけ**）。
    pub fn new(from: EclipseEvent, offset: Option<Qty<Time>>) -> Self {
        Self {
            from,
            offset: offset.unwrap_or(Qty::from_raw(0.0)),
        }
    }
}

/// モードの時刻の指定（最長継続時間の評価が使う）。どちらも無ければ指定なし。
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ModeTiming {
    #[serde(default)]
    pub when: TimeWindow,
    #[serde(default)]
    pub start: Option<EventStart>,
}

impl ModeTiming {
    /// 時刻の指定が何も無いか。
    pub fn is_unspecified(&self) -> bool {
        self.when == TimeWindow::Any && self.start.is_none()
    }
}

/// モードの並びの名前と基準（並びの先頭をどこに置くか）。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SequenceTiming {
    /// 使う並びの名前（出力に載せる。無名の並びは None）
    #[serde(default)]
    pub name: Option<String>,
    /// 並びの先頭の位置。無ければ解析の開始
    #[serde(default)]
    pub anchor: Option<EventStart>,
}

/// 最長継続時間の評価で開始をどう決めたか。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DurationTiming {
    /// 開始の基準が決まっていて、そこだけで評価した
    Fixed,
    /// 使う時間帯（`when`）だけが決まっていて、許された範囲の中でずらした
    Windowed,
    /// タイミングの指定が無いので、1 周の中でずらして最悪を取った
    #[default]
    Unspecified,
}

/// 蝕の出入りのサンプルの番号（時刻の順）。
pub(super) fn event_samples(lit: &[bool], from: EclipseEvent) -> Vec<usize> {
    (1..lit.len())
        .filter(|&k| match from {
            EclipseEvent::EclipseExit => lit[k] && !lit[k - 1],
            EclipseEvent::EclipseEntry => !lit[k] && lit[k - 1],
        })
        .collect()
}

/// 基準の時刻 + オフセット（サンプルの列の外でもよい）。基準になる出入りが無ければ None。
/// 複数あるときは解析の始めに最も近い（最初の）出入り。
pub(super) fn anchor_time(t: &[f64], lit: &[bool], r: &EventStart) -> Option<f64> {
    let k = *event_samples(lit, r.from).first()?;
    Some(t[k] + r.offset.value())
}

/// 並びの先頭の時刻。基準が無い（None）なら解析の始め。基準の出入りがサンプルに無いときは、解析の始めにして理由を返す。
pub(super) fn sequence_origin(
    t: &[f64],
    lit: &[bool],
    anchor: Option<&EventStart>,
) -> (f64, Option<String>) {
    let t0 = t.first().copied().unwrap_or(0.0);
    let Some(r) = anchor else {
        return (t0, None);
    };
    match anchor_time(t, lit, r) {
        Some(origin) => (origin, None),
        None => (
            t0,
            Some(format!(
                "The sequence anchor ({}) does not occur in the analysis span, so the sequence starts at the beginning of the span",
                anchor_name(r.from)
            )),
        ),
    }
}

/// 基準の名前（判定の文に入れる）。
pub(super) fn anchor_name(from: EclipseEvent) -> &'static str {
    match from {
        EclipseEvent::EclipseExit => "eclipse exit",
        EclipseEvent::EclipseEntry => "eclipse entry",
    }
}

/// ずらす開始のサンプル（1 周分）。窓全体が解析期間に収まるものに限り、ほかに候補があれば最初のサンプルは使わない。
/// 解析期間の終わりから「周期 + 最長継続時間 + 周期」前から始まる 1 周（前は基本のモードで定常に近づき、後ろは 1 周の回復を見る）。
/// 解析期間が足りなければ期間の始めから。`search` があれば、窓がその時間帯に重なる開始も加える
/// （蝕が期間の終わりの近くに無い時系列で、蝕に重なる開始を探すため）。
pub(super) fn start_samples(
    t: &[f64],
    period_s: f64,
    duration: f64,
    search: Option<&Range<f64>>,
) -> Vec<usize> {
    let (Some(&t0), Some(&end)) = (t.first(), t.last()) else {
        return Vec::new();
    };
    let valid = period_s.is_finite() && period_s > 0.0;
    let from = if valid {
        (end - duration - 2.0 * period_s).max(t0)
    } else {
        t0
    };
    let tol = 1e-9 * period_s.abs().max(1.0);
    let mut starts: Vec<_> = (1..t.len())
        .filter(|&k| {
            let last_orbit = t[k] >= from - tol && (!valid || t[k] < from + period_s - tol);
            last_orbit || search.is_some_and(|s| t[k] + duration > s.start && t[k] < s.end)
        })
        .take_while(|&k| t[k] + duration <= end + tol)
        .collect();
    if starts.is_empty() && t0 >= from - tol && t0 + duration <= end + tol {
        starts.push(0);
    }
    starts
}

/// 選んだ開始と、その決め方。
pub(super) struct Selection {
    pub starts: Vec<usize>,
    pub timing: DurationTiming,
    /// 指定どおりにできなかった理由（判定の警告にする）
    pub note: Option<String>,
}

/// 窓（開始 `k` から `duration`）のサンプルがすべて時間帯 `when` に入るか。
fn window_fits(t: &[f64], lit: &[bool], when: TimeWindow, k: usize, duration: f64) -> bool {
    let want = when == TimeWindow::Sunlit;
    (k..t.len())
        .take_while(|&j| t[j] < t[k] + duration)
        .all(|j| lit[j] == want)
}

/// 最長継続時間の評価でずらす開始を、候補 `all`（[`start_samples`]）からモードの時刻の指定に従って選ぶ。
pub(super) fn select_starts(
    t: &[f64],
    lit: &[bool],
    all: Vec<usize>,
    duration: f64,
    timing: &ModeTiming,
) -> Selection {
    if all.is_empty() {
        return Selection {
            starts: all,
            timing: DurationTiming::Unspecified,
            note: Some(format!(
                "The analysis span contains no sampled start where the full longest duration ({}) fits",
                quantity_text::<Time>(duration)
            )),
        };
    }
    let unspecified = |note: Option<String>| Selection {
        starts: all.clone(),
        timing: DurationTiming::Unspecified,
        note,
    };
    if let Some(r) = &timing.start {
        return fixed(t, lit, &all, r, timing.when).unwrap_or_else(|| {
            unspecified(Some(format!(
                "The start reference ({}) does not occur in the swept orbit, so the start is searched over the whole orbit",
                anchor_name(r.from)
            )))
        });
    }
    if timing.when == TimeWindow::Any {
        return unspecified(None);
    }
    let fits: Vec<usize> = all
        .iter()
        .copied()
        .filter(|&k| window_fits(t, lit, timing.when, k, duration))
        .collect();
    if fits.is_empty() {
        let note = format!(
            "The longest duration ({}) does not fit in any {} window of the orbit, so the start is searched over the whole orbit",
            quantity_text::<Time>(duration),
            if timing.when == TimeWindow::Sunlit {
                "sunlit"
            } else {
                "eclipse"
            }
        );
        return unspecified(Some(note));
    }
    Selection {
        starts: fits,
        timing: DurationTiming::Windowed,
        note: None,
    }
}

/// 開始の基準が決まっているときの候補（基準の時刻 + オフセット以後の最初のサンプル）。
/// 時間帯（`when`）も指定されていて、その開始が合わなければ警告を付ける。基準の出入りが 1 周に無ければ None。
fn fixed(
    t: &[f64],
    lit: &[bool],
    all: &[usize],
    r: &EventStart,
    when: TimeWindow,
) -> Option<Selection> {
    let mut starts: Vec<usize> = event_samples(lit, r.from)
        .into_iter()
        .filter_map(|e| {
            // 基準の時刻 + オフセット以後の最初のサンプル。ずらす 1 周の外に丸められるものは含めない
            let target = t[e] + r.offset.value();
            let k = t.partition_point(|&x| x < target);
            all.contains(&k).then_some(k)
        })
        .collect();
    starts.dedup();
    if starts.is_empty() {
        return None;
    }
    let note = (when != TimeWindow::Any
        && !starts
            .iter()
            .all(|&k| lit[k] == (when == TimeWindow::Sunlit)))
    .then(|| {
        format!(
            "The fixed start is not inside the {} window of the mode",
            if when == TimeWindow::Sunlit {
                "sunlit"
            } else {
                "eclipse"
            }
        )
    });
    Some(Selection {
        starts,
        timing: DurationTiming::Fixed,
        note,
    })
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod default_tests {
    use super::*;

    /// 基準からのずれの省略は 0 s（書いたずれはそのまま）。モードの時間帯の省略は指定なし。
    #[test]
    fn omitted_offset_and_window_take_the_analysis_defaults() {
        let start = EventStart::new(EclipseEvent::EclipseExit, None);
        assert_eq!(start.offset.value(), 0.0);
        let start = EventStart::new(EclipseEvent::EclipseEntry, Some(Qty::from_raw(-120.0)));
        assert_eq!(start.offset.value(), -120.0);
        assert_eq!(TimeWindow::default(), TimeWindow::Any);
    }
}
