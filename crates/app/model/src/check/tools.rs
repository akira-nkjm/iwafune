//! 追加の解析の設定ファイル（`tools/<ID>/tool.toml`）の検査。書かれた宣言だけを見て、コードは動かさず、コードのファイルも読まない。

use super::Ctx;
use crate::design::setting_dims::{ANY, TYPED, UNTYPED};
use crate::design::{ComputedValue, EntityKey, PUBLISHED_VALUES, SettingEntry, Tool, ToolInput};
use crate::id::{duplicates, validate_entity_id, validate_local_name};
use crate::path::{ParamPath, SettingPath, parse};
use crate::value::ValueType;
use crate::value::units::{expect_dimension, parse_dimension_name};

/// Python の予約語（入力の名前は関数の引数の名前になる）。
const PYTHON_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

pub(super) fn check_tools(ctx: &mut Ctx, entries: &[SettingEntry]) {
    let design = ctx.design;
    let ids: Vec<&str> = design.tools.keys().map(|id| id.as_str()).collect();
    for (later, first) in duplicates(ids.iter().copied()) {
        let message = format!(
            "ID `{}` duplicates `{}` (compared ignoring case)",
            ids[later], ids[first]
        );
        report(ctx, ids[later], &[], "id.duplicate", message);
    }
    for tool in design.tools.values() {
        let id = tool.id.as_str();
        if let Err(e) = validate_entity_id(id) {
            report(ctx, id, &[], "id.invalid", e.to_string());
        }
        check_program(ctx, tool);
        check_timeout(ctx, tool);
        for (name, input) in &tool.inputs {
            check_name(ctx, id, "inputs", name);
            if let Err((code, message)) = check_input(ctx, input, entries) {
                report(ctx, id, &["inputs", name], code, message);
            }
        }
        for (name, output) in &tool.outputs {
            check_name(ctx, id, "outputs", name);
            if parse_dimension_name(&output.dimension).is_err() {
                let message = format!(
                    "`{}` is not a dimension name (e.g. Mass, Power, Dimensionless)",
                    output.dimension
                );
                report(ctx, id, &["outputs", name], "tool.dimension", message);
            }
        }
    }
}

fn report(ctx: &mut Ctx, id: &str, keys: &[&str], code: &str, message: impl Into<String>) {
    ctx.error(code, &EntityKey::Tool(id.to_owned()), keys, None, message);
}

/// 動かすもの: `script` か `bin` のどちらか 1 つで、フォルダの中を指す。
fn check_program(ctx: &mut Ctx, tool: &Tool) {
    let id = tool.id.as_str();
    let (key, path) = match (&tool.script, &tool.bin) {
        (Some(script), None) => ("script", script),
        (None, Some(bin)) => ("bin", bin),
        (Some(_), Some(_)) => {
            let message = "Write only one of `script` (Python) and `bin` (an executable)";
            return report(ctx, id, &["bin"], "tool.program", message);
        }
        (None, None) => {
            let message = "Write what to run: `script` (Python) or `bin` (an executable)";
            return report(ctx, id, &[], "tool.program", message);
        }
    };
    if !stays_inside(path) {
        let message = format!(
            "`{path}` must be a file inside the folder of tool.toml, written relative to it with `/`"
        );
        report(ctx, id, &[key], "tool.program", message);
    } else if key == "script" && !path.ends_with(".py") {
        let message = format!("`{path}` is not a Python file (.py); use `bin` for an executable");
        report(ctx, id, &[key], "tool.program", message);
    }
}

/// フォルダの中を指す相対パスか（OS によらず同じ答えになるよう、文字で見る）。
fn stays_inside(path: &str) -> bool {
    !path.contains(['\\', ':'])
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && part.trim() == part)
}

fn check_timeout(ctx: &mut Ctx, tool: &Tool) {
    let Some(timeout) = &tool.timeout else {
        return;
    };
    let message = match expect_dimension(&timeout.unit, "Time") {
        Err(e) => e.to_string(),
        Ok(_) if timeout.value.is_finite() && timeout.value > 0.0 => return,
        Ok(_) => "The time limit must be positive".to_owned(),
    };
    report(ctx, tool.id.as_str(), &["timeout"], "tool.timeout", message);
}

fn check_name(ctx: &mut Ctx, id: &str, table: &str, name: &str) {
    let message = match validate_local_name(name) {
        Err(e) => e.to_string(),
        Ok(()) if PYTHON_KEYWORDS.contains(&name) => {
            format!("`{name}` is a reserved word of Python, so it cannot be an argument name")
        }
        Ok(()) => return,
    };
    report(ctx, id, &[table, name], "tool.name", message);
}

/// 誤り（コードと文）。
type Problem = (&'static str, String);

fn check_input(ctx: &Ctx, input: &ToolInput, entries: &[SettingEntry]) -> Result<(), Problem> {
    let text = match input {
        ToolInput::Computed(value) => return check_computed(value),
        ToolInput::Path(text) => text,
    };
    match parse(text).map_err(|e| ("tool.input", e.to_string()))? {
        ParamPath::Setting(path) => check_setting(&path, entries),
        ParamPath::Field { part, .. } => check_part(ctx, &part),
        ParamPath::Attr { part, attr, state } => {
            check_part(ctx, &part)?;
            check_attribute(ctx, &part, &attr, state.as_deref())
        }
    }
}

fn check_part(ctx: &Ctx, part: &str) -> Result<(), Problem> {
    if ctx.design.parts.contains_key(part) {
        return Ok(());
    }
    Err(("ref.part", format!("Part `{part}` is not defined")))
}

/// 属性の定義があり、状態の書き方が属性と部品に合うか。値が書かれていないのは誤りにしない（実行のときの不足入力）。
fn check_attribute(ctx: &Ctx, part: &str, attr: &str, state: Option<&str>) -> Result<(), Problem> {
    let design = ctx.design;
    let Some(def) = design.attribute(attr) else {
        return Err((
            "ref.attribute",
            format!("Attribute `{attr}` is not defined"),
        ));
    };
    if def.value_type == ValueType::Nozzles {
        return Err((
            "tool.input",
            format!("`{attr}` is a list of nozzles, which cannot be passed as one value"),
        ));
    }
    if let Err(names) = def.quantity_name() {
        return Err((
            "tool.dimension",
            format!(
                "The units of `{attr}` do not tell which quantity it is ({}); write `dimension` in defs/attribute/{attr}.toml",
                names.join(" or ")
            ),
        ));
    }
    let states = design
        .parts
        .get(part)
        .map_or(&[][..], |p| design.part_states(p));
    match state {
        None if def.by_state => Err((
            "tool.input",
            format!(
                "`{attr}` has a value per state; write the state too ({})",
                example_states(part, attr, states)
            ),
        )),
        Some(_) if !def.by_state => Err((
            "tool.input",
            format!("`{attr}` has no value per state; write `{part}.{attr}`"),
        )),
        Some(state) if !states.iter().any(|s| s == state) => Err((
            "tool.input",
            format!(
                "Part `{part}` has no state `{state}` ({})",
                example_states(part, attr, states)
            ),
        )),
        _ => Ok(()),
    }
}

fn example_states(part: &str, attr: &str, states: &[String]) -> String {
    if states.is_empty() {
        return "its kind has no states".to_owned();
    }
    let paths: Vec<String> = states
        .iter()
        .map(|s| format!("`{part}.{attr}.{s}`"))
        .collect();
    format!("one of {}", paths.join(", "))
}

/// 設定: 値が書かれているか、量の欄として決まったキーか。名前（局・回線など）を含むパスは、書かれているものだけを通す
/// （名前の書き間違いや、名前を変えた後の古い名前を通さないため）。
fn check_setting(path: &SettingPath, entries: &[SettingEntry]) -> Result<(), Problem> {
    let known = TYPED
        .iter()
        .chain(UNTYPED)
        .any(|d| !d.pattern.contains(&ANY) && d.matches(path));
    if known || entries.iter().any(|e| e.path == *path) {
        return Ok(());
    }
    Err((
        "ref.setting",
        format!("No value is written at `{path}`, and it is not the name of a known quantity"),
    ))
}

fn check_computed(input: &ComputedValue) -> Result<(), Problem> {
    let offered = |v: &&crate::design::PublishedValue| v.analysis == input.analysis;
    if PUBLISHED_VALUES
        .iter()
        .filter(offered)
        .any(|v| v.value == input.value)
    {
        return Ok(());
    }
    let mut names: Vec<String> = PUBLISHED_VALUES
        .iter()
        .filter(offered)
        .map(|v| format!("`{}`", v.value))
        .collect();
    let message = if names.is_empty() {
        names = PUBLISHED_VALUES
            .iter()
            .map(|v| format!("`{}`", v.analysis))
            .collect();
        names.dedup();
        format!(
            "Analysis `{}` offers no value as an input (available: {})",
            input.analysis,
            names.join(", ")
        )
    } else {
        format!(
            "Analysis `{}` offers no value `{}` (available: {})",
            input.analysis,
            input.value,
            names.join(", ")
        )
    };
    Err(("tool.input", message))
}
