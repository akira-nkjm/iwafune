//! Typst のソース。モジュール（`iwafune.typ`）は固定のテキスト（`template/iwafune.typ`）で、言語に依存する文言を持たない
//! （文言は `data.json` が持つ）。例の文書は書き出した項目とケースから作る。

use crate::labels::{Text, tr};
use crate::model::{Item, Lang, ReportData};
use std::fmt::Write;

/// Typst のモジュールのファイル名。
pub const MODULE_FILE: &str = "iwafune.typ";

/// 表と図の関数を持つ Typst のモジュール。
pub const MODULE: &str = include_str!("template/iwafune.typ");

/// 関節の項目を書き出すときだけ、モジュールの末尾に足す Typst（関節の無い設計のモジュールは変わらない）。
pub const JOINTS_MODULE: &str = include_str!("template/joints.typ");

/// 書き出す Typst のモジュール（関節の項目があれば、関節の関数を足す）。
pub fn module(data: &ReportData) -> String {
    let mut s = MODULE.to_owned();
    if data.items.contains(&Item::Joints) {
        s.push_str(JOINTS_MODULE);
    }
    s
}

/// 書き出した項目をすべて呼ぶ例の文書（`typst compile example.typ` でそのまま PDF になる）。
pub fn example(data: &ReportData) -> String {
    let lang = match data.lang {
        Lang::Ja => "ja",
        Lang::En => "en",
    };
    let mut s = String::new();
    let _ = write!(
        s,
        "// Example document: includes every exported item. Write your own text around the calls.\n\
         // Build it with `typst compile example.typ` (tested with Typst 0.15.1; for Japanese text set a CJK font with `#set text(font: …)`).\n\
         #import \"{}\": *\n\
         #set page(paper: \"a4\", margin: 20mm)\n\
         #set text(lang: \"{lang}\", size: 10pt)\n\
         #set heading(numbering: \"1.1\")\n\n\
         Model revision: #raw(revision)\n",
        MODULE_FILE
    );
    if data.values.iter().any(|v| v.key == "budget.mass.total") {
        s.push_str("\nThe total dry mass is #value(\"budget.mass.total\").\n");
    }
    for item in Item::ALL.into_iter().filter(|i| data.items.contains(i)) {
        section(&mut s, item, data);
    }
    s
}

fn section(s: &mut String, item: Item, data: &ReportData) {
    let (heading, call) = match item {
        Item::Mass => (Text::ExampleMass, "mass-table"),
        Item::ModePower => (Text::ExampleModePower, "mode-power-table"),
        Item::PowerChannels => (Text::ExamplePowerChannels, "power-channels"),
        Item::LinkBudget => (Text::ExampleLinkBudget, "link-budget"),
        Item::ThermalResult => (Text::ExampleThermalResult, "thermal-result"),
        Item::ThermalHistory => (Text::ExampleThermalHistory, "thermal-history"),
        Item::PowerHistory => (Text::ExamplePowerHistory, "power-history"),
        Item::Orbit => (Text::ExampleOrbit, "orbit-figure"),
        Item::GroundTrack => (Text::ExampleGroundTrack, "ground-track"),
        Item::Joints => (Text::ExampleJoints, "joint-table"),
    };
    let title = tr(data.lang, heading, &[]);
    let _ = writeln!(s, "\n= {title}");
    if item == Item::Joints {
        let _ = writeln!(s, "#{call}()\n#joint-angle-history()\n#joint-mass-table()");
        return;
    }
    if item.per_case() && data.cases.is_empty() {
        let _ = writeln!(s, "#{call}()");
    } else if item.per_case() {
        for case in &data.cases {
            let _ = writeln!(s, "#{call}(case: \"{case}\")");
        }
    } else {
        let _ = writeln!(s, "#{call}()");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_headings_use_report_language() {
        let mut data = ReportData {
            schema: 1,
            revision: String::new(),
            project: String::new(),
            lang: Lang::Ja,
            items: Item::ALL.to_vec(),
            cases: Vec::new(),
            tables: Vec::new(),
            figures: Vec::new(),
            values: Vec::new(),
        };
        let japanese = example(&data);
        data.lang = Lang::En;
        let english = example(&data);
        assert!(japanese.contains("\n= 質量\n"));
        assert!(english.contains("\n= Mass\n"));
    }
}
