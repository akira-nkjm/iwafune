//! 編集のコマンドの引数 → Op の列（実行はしない）。実行は `edit::run_ops`、往復の検査は `roundtrip` のテストが使う。

use super::{configurations, defs, links, nets, nouns, phases, records, requirements, tables};
use crate::args::{Command, EditOpts};
use fune_service::dto::Op;
use fune_service::edit::{self, SetText, UnsetText};
use fune_service::{ServiceError, Workspace};

/// 編集のコマンドから作った Op の列とオプション。
pub struct Edit {
    pub ops: Vec<Op>,
    pub opts: EditOpts,
}

fn one(built: Option<(Op, &EditOpts)>) -> Option<Edit> {
    built.map(|(op, opts)| Edit {
        ops: vec![op],
        opts: opts.clone(),
    })
}

/// 編集のコマンドなら Op の列を作る（読み取りのコマンドなら None）。
pub fn edit_of(ws: &Workspace, command: &Command) -> anyhow::Result<Option<Edit>> {
    Ok(match command {
        Command::Part(c) => one(nouns::part(c)?),
        Command::Mode(c) => one(nouns::mode(c)?),
        Command::Sequence(c) => one(nouns::sequence(c)?),
        Command::Acknowledged(c) => one(nouns::acknowledged(c)?),
        Command::Net(c) => nets::net(c)?.map(|(ops, opts)| Edit {
            ops,
            opts: opts.clone(),
        }),
        Command::Attr(c) => one(defs::attr(c)?),
        Command::Kind(c) => one(defs::kind(c)?),
        Command::Setting(c) => one(nouns::setting(ws, c)?),
        Command::View(c) => one(nouns::view(c)?),
        Command::Case(crate::args::CaseCmd::FromEclipse {
            id,
            at,
            mode,
            edit: opts,
        }) => Some(Edit {
            ops: vec![edit::case_from_eclipse_op(
                ws,
                &fune_service::dto::CaseFromEclipseRequest {
                    id: id.clone(),
                    at: serde_json::from_value(serde_json::Value::String(at.clone()))?,
                    mode: mode.clone(),
                },
            )?],
            opts: opts.clone(),
        }),
        Command::Case(crate::args::CaseCmd::FromSunDistance {
            id,
            at,
            mode,
            edit: opts,
        }) => Some(Edit {
            ops: vec![edit::case_from_sun_distance_op(
                ws,
                &fune_service::dto::CaseFromSunDistanceRequest {
                    id: id.clone(),
                    at: serde_json::from_value(serde_json::Value::String(at.clone()))?,
                    mode: mode.clone(),
                },
            )?],
            opts: opts.clone(),
        }),
        Command::Case(crate::args::CaseCmd::FromGeometry {
            phase,
            prefix,
            mode,
            edit: opts,
        }) => {
            let (ops, revision) = edit::cases_from_geometry_with_revision(
                ws,
                &fune_service::dto::CaseFromGeometryRequest {
                    phase: phase.clone(),
                    prefix: prefix.clone(),
                    mode: mode.clone(),
                },
            )?;
            Some(calculated(ops, revision, opts)?)
        }
        Command::Maneuver(crate::args::ManeuverCmd::SetWindow {
            id,
            min,
            edit: opts,
        }) => {
            let (op, revision) = edit::maneuver_window_with_revision(
                ws,
                &fune_service::dto::ManeuverWindowRequest {
                    id: id.clone(),
                    min: serde_json::from_value(serde_json::Value::String(min.clone()))?,
                },
            )?;
            Some(calculated(vec![op], revision, opts)?)
        }
        Command::Case(c) => one(records::case(c)?),
        Command::Source(c) => one(records::source(c)?),
        Command::Harness(c) => one(records::harness(c)?),
        Command::Maneuver(c) => one(records::maneuver(c)?),
        Command::Phase(c) => one(phases::phase(c)?),
        Command::Configuration(c) => one(configurations::configuration(c)?),
        Command::Ground(c) => one(Some(records::ground(c)?)),
        Command::Table(c) => one(Some(tables::table(c)?)),
        Command::Link(c) => one(Some(links::link(c)?)),
        Command::Project(c) => one(Some(links::project(c)?)),
        Command::Requirement(c) => one(requirements::requirement(c)?),
        Command::Catalog(c) => one(records::catalog(ws, c)?),
        Command::Set(a) => {
            let text = SetText {
                item: None,
                path: a.path.clone(),
                value: a.value.clone(),
                source: a.source.clone(),
                at: a.at.clone(),
                note: a.note.clone(),
                min: a.min.clone(),
                max: a.max.clone(),
                ops: Vec::new(),
            };
            Some(Edit {
                ops: vec![edit::set_op(ws, &text)?],
                opts: a.edit.clone(),
            })
        }
        Command::Unset { path, edit: opts } => Some(Edit {
            ops: vec![edit::unset_op(
                ws,
                &UnsetText {
                    item: None,
                    path: path.clone(),
                },
            )?],
            opts: opts.clone(),
        }),
        Command::Apply { file, edit: opts } => Some(Edit {
            ops: ops_from_file(file)?,
            opts: opts.clone(),
        }),
        _ => None,
    })
}

/// 計算に使った revision でだけ適用できるようにする。
fn calculated(ops: Vec<Op>, revision: String, opts: &EditOpts) -> anyhow::Result<Edit> {
    if let Some(expected) = &opts.base_revision
        && expected != &revision
    {
        return Err(ServiceError::Conflict {
            expected: expected.clone(),
            actual: revision,
        }
        .into());
    }
    Ok(Edit {
        ops,
        opts: EditOpts {
            base_revision: Some(revision),
            dry_run: opts.dry_run,
        },
    })
}

/// `fune apply ops.json`（GUI と同じ Op の配列の JSON。`-` で標準入力）。
pub fn ops_from_file(file: &std::path::Path) -> anyhow::Result<Vec<Op>> {
    let text = if file.as_os_str() == "-" {
        std::io::read_to_string(std::io::stdin())?
    } else {
        std::fs::read_to_string(file)?
    };
    serde_json::from_str(&text)
        .map_err(|e| anyhow::anyhow!("{}: cannot read as an array of Ops: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::{Cli, ColorChoice};
    use crate::output::Out;
    use clap::Parser;
    use fune_service::ErrorKind;

    #[test]
    fn geometry_cases_reject_an_intervening_change() {
        let dir = tempfile::tempdir().unwrap();
        edit::init_demo(dir.path(), None).unwrap();
        let ws = Workspace::open(dir.path()).unwrap();
        assert_calculated_edit_conflicts(
            &ws,
            &["case", "from-geometry", "--phase", "NOMINAL_OPS"],
            "cases/nominal_ops_sun_far.toml",
            "cases.nominal_ops_sun_far.label",
        );
    }

    #[test]
    fn maneuver_window_rejects_an_intervening_change() {
        let dir = tempfile::tempdir().unwrap();
        edit::init_demo(dir.path(), None).unwrap();
        let ws = Workspace::open(dir.path()).unwrap();
        let out = Out::new(true, ColorChoice::Never);
        let mars = Cli::try_parse_from([
            "fune",
            "maneuver",
            "add",
            "MARS",
            "--category",
            "insertion",
            "--method",
            "impulsive",
            "--thruster",
            "EPT",
            "--after",
            "DEORBIT",
            "--body",
            "mars",
            "--perigee-altitude",
            "300 km",
            "--apogee-altitude",
            "33000 km",
        ])
        .unwrap();
        let setup = edit_of(&ws, &mars.command).unwrap().unwrap();
        super::super::edit::run_ops(&ws, setup.ops, &setup.opts, &out).unwrap();
        assert_calculated_edit_conflicts(
            &ws,
            &["maneuver", "set-window", "MARS", "--min", "dv"],
            "maneuvers/MARS.toml",
            "maneuvers.MARS.label",
        );
    }

    fn assert_calculated_edit_conflicts(ws: &Workspace, args: &[&str], path: &str, field: &str) {
        let out = Out::new(true, ColorChoice::Never);
        let cli = Cli::try_parse_from(std::iter::once("fune").chain(args.iter().copied())).unwrap();
        let initial = edit_of(ws, &cli.command).unwrap().unwrap();
        super::super::edit::run_ops(ws, initial.ops, &initial.opts, &out).unwrap();
        let calculated = edit_of(ws, &cli.command).unwrap().unwrap();
        let concurrent = Cli::try_parse_from(["fune", "set", field, "Concurrent edit"]).unwrap();
        let change = edit_of(ws, &concurrent.command).unwrap().unwrap();
        super::super::edit::run_ops(ws, change.ops, &change.opts, &out).unwrap();
        let file = ws.root().join(path);
        let before = std::fs::read(&file).unwrap();
        let error = super::super::edit::run_ops(ws, calculated.ops, &calculated.opts, &out)
            .expect_err("an edit calculated against an old revision must be refused");
        assert_eq!(
            error.downcast_ref::<ServiceError>().unwrap().kind(),
            ErrorKind::Conflict
        );
        assert_eq!(std::fs::read(&file).unwrap(), before);
    }
}
