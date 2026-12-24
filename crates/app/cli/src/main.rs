//! # fune — CLI
//!
//! 引数の解析と表示だけをする。処理はすべて `fune_service` を呼ぶ。
//!
//! | モジュール | 責務 |
//! |---|---|
//! | `args` | clap の定義（`fune <名詞> <動詞>` と短縮） |
//! | `cmd` | コマンドごとに service を呼び、結果を表示する |
//! | `output` | 表・色・状態の行・JSON |
//! | `diag` | 診断の表示（miette） |
//! | `update_notice` | 新しい版の知らせ（端末のときだけ・1 日 1 回まで） |
//!
//! 終了コード: 0 正常 / 1 検証エラー / 2 引数エラー / 3 競合。

mod args;
mod cmd;
mod diag;
mod output;
mod update_notice;

use clap::Parser;
use fune_service::{ErrorKind, ServiceError};
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = match args::Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            if !error.use_stderr()
                || !std::env::args_os()
                    .skip(1)
                    .take_while(|arg| arg != "--")
                    .any(|arg| arg == "--json")
            {
                error.exit();
            }
            let out = output::Out::new(true, args::ColorChoice::Never);
            return ExitCode::from(report(&out, &error.into()));
        }
    };
    let out = output::Out::new(cli.global.json, cli.global.color);
    let lookup = update_notice::start(&cli.command, cli.global.json);
    let result = cmd::run(&cli, &out);
    if let Some(lookup) = lookup {
        lookup.finish();
    }
    match result {
        Ok(code) => ExitCode::from(code),
        Err(e) => ExitCode::from(report(&out, &e)),
    }
}

/// エラーを表示して終了コードを返す。
fn report(out: &output::Out, e: &anyhow::Error) -> u8 {
    let Some(se) = e.downcast_ref::<ServiceError>() else {
        if out.json {
            let body = serde_json::json!({ "error": { "code": "cli_error", "message": format!("{e:#}") }, "diagnostics": [] });
            println!("{body}");
        } else {
            out.fail(format!("{e:#}"));
        }
        return 2;
    };
    if out.json {
        if let Ok(text) = serde_json::to_string_pretty(&se.envelope()) {
            println!("{text}");
        }
    } else {
        out.fail(se);
        if !se.diagnostics().is_empty() {
            eprint!("{}", diag::render(se.diagnostics(), out.color));
        }
    }
    exit_code(se.kind())
}

/// エラーの分類 → 終了コード。
fn exit_code(kind: ErrorKind) -> u8 {
    match kind {
        ErrorKind::Validation | ErrorKind::Internal => 1,
        ErrorKind::InvalidInput | ErrorKind::NotFound => 2,
        ErrorKind::Conflict => 3,
    }
}
