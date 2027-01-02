//! コマンドごとの処理。どれも service を呼んで表示するだけ。
//!
//! | モジュール | コマンド |
//! |---|---|
//! | `common` | コマンド間で共有する型・引数補助・出所の表示 |
//! | `parts` | part ls/show |
//! | `read` | status・check・get・mode ls/table・net ls・attr ls・kind ls・setting ls・view ls・case/source/harness ls |
//! | `ops` | 編集のコマンドの引数 → Op の列（`nouns`・`records` の組み立てを呼ぶ） |
//! | `nouns` | part・mode・setting・view の編集の引数 → Op |
//! | `nets` | net の編集の引数 → Op |
//! | `defs` | attr/kind の add・replace・rm の引数 → Op |
//! | `requirements` | requirement add/set/rm の引数 → Op、requirement ls・compliance |
//! | `records` | case・source・harness・catalog・part point の引数 → Op |
//! | `configurations` | configuration add/set/rm/rename/unset-pose の引数 → Op、configuration ls/show |
//! | `links` | link add/rm/rename・project set/unset の引数 → Op |
//! | `catalog` | catalog ls/show/fetch/update と、catalog source add/rm のあとの案内 |
//! | `edit` | Op の列の適用と結果の表示・init・undo / redo |
//! | `units` | units ls/parse/format |
//! | `analyze` | analyze・budget |
//! | `tools` | tool approve と、自作の解析の analyze（`tools.<ID>`） |
//! | `interrupt` | Ctrl-C を、動いている自作の解析に伝える旗 |
//! | `pages` | mode view（GUI のモードの見方と同じ DTO を表にする） |
//! | `gui` | gui |
//! | `report` | report export（表と図のファイルを書き出す） |
//! | `geometry` | geometry export（形状データの JSON を書き出す） |
//! | `data` | data status/fetch |
//! | `skill` | skill show/install（エージェント向けの skill の本文の表示と書き込み。プロジェクト不要） |
//! | `self_update` | self-update（実行中の `fune` の置き換え。プロジェクト不要） |

mod analyze;
mod catalog;
mod common;
mod configurations;
mod data;
mod defs;
mod edit;
mod fix_hints;
mod geometry;
mod gui;
mod interrupt;
mod links;
mod maneuvers;
mod nets;
mod nouns;
mod ops;
mod orbit;
mod output_tables;
mod pages;
mod parts;
mod phases;
mod read;
mod records;
mod report;
mod requirements;
#[cfg(test)]
mod roundtrip;
mod self_update;
mod skill;
mod tables;
mod thermal;
mod tools;
mod units;

use crate::args::{Cli, Command, PartCmd, PlaceArgs, ToolCmd};
use crate::output::Out;
use fune_service::Workspace;

/// コマンドを実行して終了コードを返す。
pub fn run(cli: &Cli, out: &Out) -> anyhow::Result<u8> {
    fune_service::data::install_cached_datasets();
    let g = &cli.global;
    match &cli.command {
        Command::Units(c) => units::run(c, out),
        Command::Data(c) => data::run(c, out),
        Command::SelfUpdate { check, version } => self_update::run(*check, version.as_deref(), out),
        Command::Skill(c) => skill::run(c, &g.dir, out),
        Command::Gui {
            port,
            host,
            allow_host,
            no_open,
            no_token,
        } => gui::run(&open(g)?, host, *port, allow_host, *no_open, *no_token, out),
        Command::Analyze(a) if a.target == "ls" => analyze::ls(out),
        Command::Analyze(a) if tools::is_tool(&a.target) => tools::run(&open(g)?, a, out),
        Command::Analyze(a) => analyze::run(&open(g)?, a, out),
        Command::Tool(ToolCmd::Approve { id }) => tools::approve(&open(g)?, id, out),
        Command::Budget { kind, case, ops } => {
            analyze::budget(&open(g)?, kind, case.as_deref(), ops.as_deref(), out)
        }
        Command::Report(c) => report::run(&open(g)?, c, out),
        Command::Geometry(c) => geometry::run(&open(g)?, c, out),
        Command::Fmt { check } => {
            let result = fune_service::format::format_design(
                &open(g)?,
                &fune_service::dto::FormatDesignRequest { check: *check },
            )?;
            if out.json {
                out.json(&result)?;
            } else {
                for path in &result.changed {
                    println!("{path}");
                }
            }
            Ok(u8::from(*check && !result.changed.is_empty()))
        }
        Command::History => edit::history(&open(g)?, out),
        Command::Undo => edit::step(&open(g)?, false, out),
        Command::Redo => edit::step(&open(g)?, true, out),
        Command::Init {
            directory,
            name,
            demo,
        } => edit::init(&g.dir, directory.as_deref(), name.as_deref(), *demo, out),
        Command::Status => read::status(&open(g)?, out),
        Command::Check { deny_warnings } => read::check(&open(g)?, *deny_warnings, out),
        Command::Get { path, state } => read::get(&open(g)?, path, state.as_deref(), out),
        Command::Part(PartCmd::Place(
            p @ PlaceArgs {
                body_pos: Some(position),
                ..
            },
        )) => edit::run_body_place(&open(g)?, p, position, out),
        command => {
            let ws = open(g)?;
            if let Some(code) = read_more(command, &ws, out)? {
                return Ok(code);
            }
            let Some(e) = ops::edit_of(&ws, command)? else {
                anyhow::bail!("this command is not handled here");
            };
            let code = edit::run_ops(&ws, e.ops, &e.opts, out)?;
            if let Command::Catalog(c) = command {
                catalog::after_edit(c, &e.opts, out);
            }
            Ok(code)
        }
    }
}

/// 名詞のコマンドのうち読み取りのもの（`ls`・`show`・`table`）。
fn read_more(command: &Command, ws: &Workspace, out: &Out) -> anyhow::Result<Option<u8>> {
    match command {
        Command::Part(c) => parts::part(ws, c, out),
        Command::Mode(c) => read::mode(ws, c, out),
        Command::Sequence(c) => read::sequence(ws, c, out),
        Command::Thermal(c) => thermal::thermal(ws, c, out),
        Command::Net(c) => read::net(ws, c, out),
        Command::Attr(c) => read::attr(ws, c, out),
        Command::Kind(c) => read::kind(ws, c, out),
        Command::Setting(c) => read::setting(ws, c, out),
        Command::View(c) => read::view(ws, c, out),
        Command::Case(c) => read::case(ws, c, out),
        Command::Source(c) => read::source(ws, c, out),
        Command::Harness(c) => read::harness(ws, c, out),
        Command::Maneuver(c) => maneuvers::ls(ws, c, out),
        Command::Phase(c) => phases::read(ws, c, out),
        Command::Orbit(c) => orbit::read(ws, c, out),
        Command::Configuration(c) => configurations::read(ws, c, out),
        Command::Requirement(c) => requirements::read(ws, c, out),
        Command::Catalog(c) => catalog::read(ws, c, out),
        _ => Ok(None),
    }
}

fn open(g: &crate::args::GlobalOpts) -> anyhow::Result<Workspace> {
    Ok(Workspace::open(&g.dir)?)
}
