//! 表のデータ（`tables/<ID>.toml` と `tables/<ID>.csv`）の読み込み。**表の CSV の書き方を決めるのはここだけ**
//! （書き出し `crate::write::table` も、ここの見出しと上限を使う）。
//!
//! 1 行目が見出しで、列は名前で探す（並びは自由。知らない列は読まない）。空行と `#` で始まる行は飛ばす。
//! 引用符は使えない（数値と日時だけの表なので要らない）。誤りはファイルと行を付けた診断にし、1 つでもあれば行を渡さない
//! （残りの行だけで計算を続けない）。

use super::decode::Decoder;
use fune_model::Severity;
use fune_model::design::{DataTable, DataTableRow, TableTime};
use fune_model::id::Id;
use std::sync::Arc;

/// 時刻の列の見出し。
pub(crate) const TIME: &str = "time";
/// 位置と速度の列の見出し。
pub(crate) const COMPONENTS: [&str; 6] = ["x", "y", "z", "vx", "vy", "vz"];
/// 行の数の上限（解析の入力ごとに表を持つので、大きすぎる表は間引いてもらう）。
pub(crate) const MAX_ROWS: usize = 100_000;
/// 1 つのファイルで知らせる行の誤りの数。
const MAX_REPORTED: usize = 5;

/// 誤り（行, 文）。
type Problem = (Option<u32>, String);

impl Decoder<'_> {
    /// `tables/<id>.toml` と、対になる CSV を読む。
    pub(super) fn read_table(&mut self, path: &str, id: &str) {
        let Some(mut table) = self.parse::<DataTable>(path) else {
            return;
        };
        table.id = Id::new(id);
        let data = DataTable::data_file(id);
        match self.text(&data) {
            None => self.diag(
                Severity::Error,
                "table.no_data",
                path,
                None,
                format!("The table has no data file ({data} not found)"),
            ),
            Some(text) => match rows(text, table.units.time.is_some()) {
                Ok(rows) => table.rows = Some(Arc::new(rows)),
                Err(problems) => {
                    for (line, message) in problems {
                        self.diag(Severity::Error, "table.syntax", &data, line, message);
                    }
                }
            },
        }
        self.design.tables.insert(Id::new(id), table);
    }

    /// 単位などを書く TOML の無い、`tables/` の直下の CSV を知らせる（読まれないので）。
    pub(super) fn report_undeclared_tables(&mut self) {
        let undeclared: Vec<String> = self
            .files
            .paths()
            .filter(|p| {
                p.strip_suffix(".csv")
                    .and_then(|stem| stem.strip_prefix("tables/"))
                    .is_some_and(|id| {
                        !id.contains('/') && !self.files.contains(&crate::layout::table_file(id))
                    })
            })
            .map(str::to_owned)
            .collect();
        for path in undeclared {
            let toml = path.replace(".csv", ".toml");
            self.diag(
                Severity::Warning,
                "table.undeclared",
                &path,
                None,
                format!("This data file is not read because {toml}, which gives its units and frame, does not exist"),
            );
        }
    }
}

/// CSV の本文 → 行。`elapsed` なら時刻は数値、そうでなければ日時の文字列。
fn rows(text: &str, elapsed: bool) -> Result<Vec<DataTableRow>, Vec<Problem>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = (1u32..)
        .zip(text.lines())
        .map(|(n, l)| (n, l.trim()))
        .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'));
    let Some((header_line, header)) = lines.next() else {
        return Err(vec![(None, "The table is empty".to_owned())]);
    };
    let columns = Columns::find(header).map_err(|e| vec![(Some(header_line), e)])?;
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    for (line, text) in lines {
        if out.len() == MAX_ROWS {
            problems.push((
                Some(line),
                format!("The table has more than {MAX_ROWS} rows; thin it out"),
            ));
            break;
        }
        match columns.row(line, text, elapsed) {
            Ok(row) => out.push(row),
            Err(e) => problems.push((Some(line), e)),
        }
        if problems.len() == MAX_REPORTED {
            break;
        }
    }
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems)
    }
}

/// 使う列の位置。
struct Columns {
    count: usize,
    time: usize,
    components: [usize; 6],
}

impl Columns {
    fn find(header: &str) -> Result<Self, String> {
        let names: Vec<&str> = header.split(',').map(str::trim).collect();
        let find = |name: &str| {
            let mut at = names.iter().enumerate().filter(|(_, n)| **n == name);
            match (at.next(), at.next()) {
                (Some((i, _)), None) => Ok(i),
                (None, _) => Err(format!(
                    "The header has no `{name}` column (needed: {TIME}, {})",
                    COMPONENTS.join(", ")
                )),
                _ => Err(format!("The header has more than one `{name}` column")),
            }
        };
        let mut components = [0; 6];
        for (slot, name) in components.iter_mut().zip(COMPONENTS) {
            *slot = find(name)?;
        }
        Ok(Self {
            count: names.len(),
            time: find(TIME)?,
            components,
        })
    }

    fn row(&self, line: u32, text: &str, elapsed: bool) -> Result<DataTableRow, String> {
        let cells: Vec<&str> = text.split(',').map(str::trim).collect();
        if cells.len() != self.count {
            return Err(format!(
                "The row has {} columns but the header has {}",
                cells.len(),
                self.count
            ));
        }
        let number = |column: usize, name: &str| {
            cells[column]
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("`{}` in column `{name}` is not a number", cells[column]))
        };
        let time = if elapsed {
            TableTime::Elapsed(number(self.time, TIME)?)
        } else {
            TableTime::Date(cells[self.time].to_owned())
        };
        let mut values = [0.0; 6];
        for ((slot, column), name) in values.iter_mut().zip(self.components).zip(COMPONENTS) {
            *slot = number(column, name)?;
        }
        let [x, y, z, vx, vy, vz] = values;
        Ok(DataTableRow {
            line,
            time,
            position: [x, y, z],
            velocity: [vx, vy, vz],
        })
    }
}
