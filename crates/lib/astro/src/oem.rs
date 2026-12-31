//! CCSDS OEM（Orbit Ephemeris Message、CCSDS 502.0-B）の KVN 形式の読み取り。**OEM の書き方を知るのはここだけ**。
//!
//! 読むのは状態の行（時刻、位置 [km]、速度 [km/s]）と、それを解釈するのに要る見出しだけ。加速度の列と共分散は読まない。
//! 表せないもの（J2000 の赤道でない座標系、知らない時刻系）は近いものとみなさず、理由を付けて断る。断るのは選んだ区間
//! （[`OemSegment::states`]）だけなので、ほかの区間に表せないものがあってもよい。
//!
//! 時刻は UTC に直す。TAI・TT・TDB・GPS は、2017-01-01 からの TAI − UTC = 37 s で直し、それより前の日付は断る
//! （TDB と TT の差は 2 ms 未満なので同じとみなす）。

use crate::time::Epoch;

/// 2017-01-01 からの TAI − UTC [s]。
const TAI_MINUS_UTC_S: f64 = 37.0;
/// [`TAI_MINUS_UTC_S`] を使える最初の日時。
const TAI_MINUS_UTC_FROM: (i64, u32, u32) = (2017, 1, 1);
/// TT − TAI [s]（定義値）。
const TT_MINUS_TAI_S: f64 = 32.184;
/// TAI − GPS [s]（定義値）。
const TAI_MINUS_GPS_S: f64 = 19.0;
/// J2000 平均赤道の座標系の綴り。ICRF・GCRF との向きの差は 0.03″ 未満で、天体暦と同じく区別しない。
const J2000_EQUATOR: [&str; 4] = ["EME2000", "J2000", "ICRF", "GCRF"];

/// 読めない理由（分かれば OEM の行番号）。
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{}{message}", line.map(|l| format!("line {l}: ")).unwrap_or_default())]
pub struct OemError {
    pub line: Option<u32>,
    pub message: String,
}

/// 誤りを作る。
fn error<T>(line: u32, message: impl Into<String>) -> Result<T, OemError> {
    Err(OemError {
        line: Some(line),
        message: message.into(),
    })
}

/// 読んだファイル。
#[derive(Debug, Clone, PartialEq)]
pub struct Oem {
    header: Vec<(String, String)>,
    /// 区間（見出しと状態の行の組。1 つ以上）
    pub segments: Vec<OemSegment>,
}

/// 区間 1 つ（書かれたまま。解釈は [`OemSegment::states`]）。
#[derive(Debug, Clone, PartialEq)]
pub struct OemSegment {
    /// `META_START` の行
    line: u32,
    meta: Vec<(String, String)>,
    rows: Vec<RawRow>,
}

#[derive(Debug, Clone, PartialEq)]
struct RawRow {
    line: u32,
    time: String,
    values: [f64; 6],
}

/// 状態の行。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OemState {
    /// 時刻（UTC）
    pub time: Epoch,
    pub position_km: [f64; 3],
    pub velocity_km_s: [f64; 3],
}

/// 読んでいる場所。
enum Place {
    Header,
    Meta,
    Data,
    Covariance,
}

/// 見出しの値（無ければ `None`）。
fn value<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    let found = pairs.iter().find(|(k, _)| k == key);
    found.map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
}

impl Oem {
    /// KVN の本文を読む。
    pub fn parse(text: &str) -> Result<Self, OemError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        if text.trim_start().starts_with('<') {
            return error(1, "This is an XML file; only the KVN (text) form is read");
        }
        let mut oem = Self {
            header: Vec::new(),
            segments: Vec::new(),
        };
        let mut place = Place::Header;
        let lines = (1u32..).zip(text.lines()).map(|(n, l)| (n, l.trim()));
        for (line, text) in lines.filter(|(_, l)| !l.is_empty() && !is_comment(l)) {
            if oem.header.is_empty() && !text.starts_with("CCSDS_OEM_VERS") {
                return error(line, "Not a CCSDS OEM file (no CCSDS_OEM_VERS at the top)");
            }
            place = oem.read_line(place, line, text)?;
        }
        if matches!(place, Place::Meta) || oem.segments.is_empty() {
            return Err(OemError {
                line: None,
                message:
                    "The file ends before the first state (no complete META_START … META_STOP)"
                        .to_owned(),
            });
        }
        Ok(oem)
    }

    fn read_line(&mut self, place: Place, line: u32, text: &str) -> Result<Place, OemError> {
        Ok(match (place, text) {
            (Place::Header | Place::Data, "META_START") => {
                self.segments.push(OemSegment {
                    line,
                    meta: Vec::new(),
                    rows: Vec::new(),
                });
                Place::Meta
            }
            (Place::Header, _) => {
                self.header.push(pair(line, text)?);
                Place::Header
            }
            (Place::Meta, "META_STOP") => Place::Data,
            (Place::Data, "COVARIANCE_START") => Place::Covariance,
            (Place::Covariance, "COVARIANCE_STOP") => Place::Data,
            (Place::Covariance, _) => Place::Covariance,
            (place @ (Place::Meta | Place::Data), _) => {
                // 区間は `META_START` で足してある
                if let Some(segment) = self.segments.last_mut() {
                    if matches!(place, Place::Meta) {
                        segment.meta.push(pair(line, text)?);
                    } else {
                        segment.rows.push(raw_row(line, text)?);
                    }
                }
                place
            }
        })
    }

    /// 作成者（`ORIGINATOR`）。
    pub fn originator(&self) -> Option<&str> {
        value(&self.header, "ORIGINATOR")
    }

    /// 作成日（`CREATION_DATE`）。
    pub fn creation_date(&self) -> Option<&str> {
        value(&self.header, "CREATION_DATE")
    }
}

fn is_comment(line: &str) -> bool {
    line.split_whitespace().next() == Some("COMMENT")
}

/// `KEY = value`。
fn pair(line: u32, text: &str) -> Result<(String, String), OemError> {
    match text.split_once('=') {
        Some((k, v)) => Ok((k.trim().to_owned(), v.trim().to_owned())),
        None => error(line, format!("Expected `KEYWORD = value`, found `{text}`")),
    }
}

/// 状態の行（時刻と 6 成分。加速度の 3 成分が続いてもよい）。
fn raw_row(line: u32, text: &str) -> Result<RawRow, OemError> {
    let cells: Vec<&str> = text.split_whitespace().collect();
    if cells.len() != 7 && cells.len() != 10 {
        return error(
            line,
            format!(
                "Expected a time, a position and a velocity (7 columns, or 10 with the acceleration), found {} columns",
                cells.len()
            ),
        );
    }
    let mut values = [0.0; 6];
    for (slot, cell) in values.iter_mut().zip(&cells[1..]) {
        *slot = match cell.parse::<f64>() {
            Ok(v) if v.is_finite() => v,
            _ => return error(line, format!("`{cell}` is not a number")),
        };
    }
    Ok(RawRow {
        line,
        time: cells[0].to_owned(),
        values,
    })
}

impl OemSegment {
    fn required(&self, key: &str) -> Result<&str, OemError> {
        match value(&self.meta, key) {
            Some(v) => Ok(v),
            None => error(self.line, format!("The metadata has no {key}")),
        }
    }

    /// 物体の名前（`OBJECT_NAME`）。
    pub fn object_name(&self) -> Option<&str> {
        value(&self.meta, "OBJECT_NAME")
    }

    /// 原点の天体の綴り（`CENTER_NAME`）。
    pub fn center_name(&self) -> Result<&str, OemError> {
        self.required("CENTER_NAME")
    }

    /// 座標系の綴り（`REF_FRAME`）。
    pub fn frame(&self) -> Result<&str, OemError> {
        self.required("REF_FRAME")
    }

    /// 時刻系の綴り（`TIME_SYSTEM`）。
    pub fn time_system(&self) -> Result<&str, OemError> {
        self.required("TIME_SYSTEM")
    }

    /// 書かれたままの最初と最後の時刻（区間を選んでもらうときの説明用）。
    pub fn written_span(&self) -> Option<(&str, &str)> {
        let (first, last) = (self.rows.first()?, self.rows.last()?);
        Some((first.time.as_str(), last.time.as_str()))
    }

    /// J2000 平均赤道の状態の列（UTC、時刻の昇順、2 つ以上）。`USEABLE_START_TIME`・`USEABLE_STOP_TIME` があれば、
    /// その中の行だけ（外の行は補間のためのもので、使ってよい範囲ではない）。
    pub fn states(&self) -> Result<Vec<OemState>, OemError> {
        let frame = self.frame()?;
        if !J2000_EQUATOR.contains(&frame.to_ascii_uppercase().as_str()) {
            return error(
                self.line,
                format!(
                    "The frame {frame} cannot be imported (only {}); export the file in one of them",
                    J2000_EQUATOR.join(", ")
                ),
            );
        }
        let system = self.time_system()?;
        let limit = |key: &str| {
            value(&self.meta, key)
                .map(|text| self.utc(text, system, self.line))
                .transpose()
        };
        let (from, to) = (limit("USEABLE_START_TIME")?, limit("USEABLE_STOP_TIME")?);
        let mut states: Vec<OemState> = Vec::with_capacity(self.rows.len());
        for row in &self.rows {
            let time = self.utc(&row.time, system, row.line)?;
            if from.is_some_and(|t| time.seconds_since(t) < 0.0)
                || to.is_some_and(|t| time.seconds_since(t) > 0.0)
            {
                continue;
            }
            if states
                .last()
                .is_some_and(|s| time.seconds_since(s.time) <= 0.0)
            {
                return error(
                    row.line,
                    "The time is not after the time of the row before it",
                );
            }
            let [x, y, z, vx, vy, vz] = row.values;
            states.push(OemState {
                time,
                position_km: [x, y, z],
                velocity_km_s: [vx, vy, vz],
            });
        }
        if states.len() < 2 {
            return error(
                self.line,
                format!(
                    "At least two usable states are needed, found {}",
                    states.len()
                ),
            );
        }
        Ok(states)
    }

    /// 時刻系 `system` の日時 → UTC。
    fn utc(&self, text: &str, system: &str, line: u32) -> Result<Epoch, OemError> {
        let Some(written) = parse_time(text) else {
            return error(line, format!("Cannot read the time `{text}`"));
        };
        // 書かれた時刻 − UTC
        let ahead_s = match system.to_ascii_uppercase().as_str() {
            "UTC" => return Ok(written),
            "TAI" => TAI_MINUS_UTC_S,
            "TT" | "TDB" => TAI_MINUS_UTC_S + TT_MINUS_TAI_S,
            "GPS" => TAI_MINUS_UTC_S - TAI_MINUS_GPS_S,
            _ => {
                return error(
                    self.line,
                    format!(
                        "The time system {system} cannot be imported (only UTC, TAI, TT, TDB, GPS)"
                    ),
                );
            }
        };
        let (year, month, day) = TAI_MINUS_UTC_FROM;
        let utc = written.plus_seconds(-ahead_s);
        if utc.seconds_since(Epoch::from_calendar(year, month, day, 0, 0, 0.0)) < 0.0 {
            return error(
                line,
                format!(
                    "Times in {system} can be converted to UTC only from {year}-01-01; export the file in UTC"
                ),
            );
        }
        Ok(utc)
    }
}

/// `YYYY-MM-DDThh:mm:ss[.f][Z]` か `YYYY-DDDThh:mm:ss[.f][Z]`（通日）。[`Epoch::parse`] はミリ秒に丸めるので、
/// 秒の小数は分けて読んで後から足す（近い行の時刻を同じにしない）。
fn parse_time(text: &str) -> Option<Epoch> {
    let text = text.strip_suffix(['Z', 'z']).unwrap_or(text);
    let (whole, fraction_s) = match text.split_once('.') {
        Some((whole, digits)) => (whole, fraction(digits)?),
        None => (text, 0.0),
    };
    let (date, clock) = whole.split_once('T')?;
    // 小数を付けられるのは秒だけ（`hh:mm.5` は読まない）
    if whole != text && clock.split(':').count() != 3 {
        return None;
    }
    let time = match date.split_once('-').filter(|(_, d)| d.len() == 3) {
        None => Epoch::parse(whole).ok()?,
        Some((year, day)) => {
            let start = Epoch::parse(&format!("{year}-01-01T{clock}")).ok()?;
            let day: u16 = day.parse().ok().filter(|d| *d >= 1)?;
            let time = start.plus_seconds(f64::from(day - 1) * crate::constants::SECONDS_PER_DAY);
            // 年の日数を超えた通日は、次の年の通日に化ける
            (time.day_of_year_and_seconds().0 == day).then_some(time)?
        }
    };
    Some(time.plus_seconds(fraction_s))
}

/// 小数点の後の数字 → 秒。
fn fraction(digits: &str) -> Option<f64> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    format!("0.{digits}").parse().ok()
}

#[cfg(test)]
mod tests;
