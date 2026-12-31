//! `fune tool new` のひな形と、`fune tool add` の設定ファイル。利用者が読んで書き換える文章なので、英語で書く。

use super::Language;

/// Rust のひな形の実行ファイルの名前（パッケージの名前に使えない ID があるので、ID は使わない）。
const RUST_BINARY: &str = "analysis";

const PYTHON: &str = r#"# /// script
# requires-python = ">=3.10"
# dependencies = []        # packages, for example ["numpy>=2"]; then run: uv lock --script <this file>
# ///
"""An example: the weight of the satellite on the ground. Replace it with your own calculation."""

from fune_tool import check, quantity, run


def analysis(mass):
    # The arguments are the names in [inputs] of tool.toml. Take a number in the unit your formula uses.
    weight = mass.value("kg") * 9.80665

    # The names are those in [outputs]. Give each number its unit.
    outputs = {"weight": quantity(weight, "N")}

    # Optional: verdicts, "ok", "warning" or "violation".
    checks = [check("weight_is_positive", "ok" if weight > 0 else "violation", f"{weight:.1f} N")]
    return outputs, checks


run(analysis)
"#;

const RUST: &str = r#"//! An example: the weight of the satellite on the ground. Replace it with your own calculation.
//! fune gives the inputs as JSON and reads the result as JSON (`fune-tool/1`).

use serde_json::{Value, json};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let request = std::fs::read_to_string(std::env::var("FUNE_TOOL_REQUEST")?)?;
    let request: Value = serde_json::from_str(&request)?;
    let result = match analysis(&request["inputs"]) {
        Ok(result) => result,
        Err(reason) => json!({ "protocol": "fune-tool/1", "status": "failed", "error": reason }),
    };
    std::fs::write(std::env::var("FUNE_TOOL_RESPONSE")?, result.to_string())?;
    Ok(())
}

fn analysis(inputs: &Value) -> Result<Value, String> {
    let mass = si(&inputs["mass"], "Mass")?; // kg
    let weight = mass * 9.80665;
    Ok(json!({
        "protocol": "fune-tool/1",
        "status": "ok",
        // The names are those in [outputs] of tool.toml. Give each number its unit.
        "output": { "weight": { "value": weight, "unit": "N" } },
        // Optional: verdicts, "ok", "warning" or "violation".
        "checks": [{
            "key": "weight_is_positive",
            "verdict": if weight > 0.0 { "ok" } else { "violation" },
            "message": format!("{weight:.1} N"),
        }],
    }))
}

/// The number of an input. fune gives it in SI units; the check finds a wrong path in tool.toml.
fn si(input: &Value, dimension: &str) -> Result<f64, String> {
    if input["dimension"] != dimension {
        return Err(format!("expected {dimension}, got {input}"));
    }
    input["value"].as_f64().ok_or_else(|| format!("expected one number, got {input}"))
}
"#;

const CARGO: &str = r#"[package]
name = "analysis"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
serde_json = "1"

# Keeps this package apart from a workspace in a directory above.
[workspace]
"#;

/// 例の設定ファイルの、動かすもの以外。
const EXAMPLE_VALUES: &str = r#"# timeout   = { value = 5, unit = "min" }        # 60 s unless written

[inputs]                                          # the name in the code = the value to pass
mass = { analysis = "structure.mass_properties", value = "total_mass" }
# altitude = "conditions.orbit.altitude"          # a setting
# aperture = "CAM.aperture"                       # an attribute of a part

[outputs]
weight = { dimension = "Force", label = "Weight on the ground" }
"#;

/// ひな形のファイル（フォルダからの相対パス, 本文）。
pub(super) fn files(id: &str, language: Language) -> Vec<(String, String)> {
    let settings = |program: String| {
        (
            "tool.toml".to_owned(),
            format!("label       = \"{id}\"\n{program}\n{EXAMPLE_VALUES}"),
        )
    };
    match language {
        Language::Python => vec![
            settings(format!("script      = \"{id}.py\"")),
            (format!("{id}.py"), PYTHON.to_owned()),
        ],
        Language::Rust => vec![
            settings(format!(
                "bin         = \"target/release/{RUST_BINARY}\"   # build it with: cargo build --release"
            )),
            ("Cargo.toml".to_owned(), CARGO.to_owned()),
            ("src/main.rs".to_owned(), RUST.to_owned()),
            (".gitignore".to_owned(), "/target\n".to_owned()),
        ],
    }
}

/// 取り込んだファイル `name` の設定ファイル。入力と出力は、利用者が書く。
pub(super) fn settings_of_existing(name: &str, python: bool) -> String {
    let key = if python { "script" } else { "bin" };
    // TOML の文字列は JSON の文字列の書き方で読める
    let name = serde_json::Value::from(name);
    format!(
        r#"{key} = {name}

[inputs]                                          # the name in the code = the value to pass
# mass     = {{ analysis = "structure.mass_properties", value = "total_mass" }}
# altitude = "conditions.orbit.altitude"

[outputs]
# force = {{ dimension = "Force", label = "Drag force" }}
"#
    )
}
