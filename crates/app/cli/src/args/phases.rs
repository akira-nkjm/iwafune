//! フェーズのサブコマンド（`fune phase …`）。綴りは `fune_ops::to_cli` と同じにする。`set` は無ければ作り、あれば見出しの欄を置き換える
//! （軌道 `[orbit]` と姿勢則 `[law.<モード>]` は `--orbit`・`--field` を書かなければ今のまま残し、書けば 1 回の編集で置き換える。
//! 1 値ずつ書くのは `set-field`・`unset-field`）。

use super::EditOpts;
use clap::{Args, Subcommand};

/// `fune phase …`
#[derive(Debug, Subcommand)]
pub enum PhaseCmd {
    /// List phases (in order)
    Ls,
    /// Show a phase with its orbit and attitude law overrides
    Show { id: String },
    /// Add a phase (refused if the ID exists)
    Add(PhaseArgs),
    /// Write a phase (create it, or replace its heading fields if it exists: heading fields not given are removed and listed in the output;
    /// the orbit and attitude law overrides are kept unless `--orbit` or `--field` is given, and are changed one value at a time with `set-field`)
    Set(PhaseArgs),
    /// Remove a phase (refused while an analysis case refers to it)
    Rm {
        id: String,
        #[command(flatten)]
        edit: EditOpts,
    },
    /// Rename a phase (analysis cases that refer to it follow)
    Rename {
        id: String,
        to: String,
        #[command(flatten)]
        edit: EditOpts,
    },
    /// Write one value of the orbit override (`orbit.<key>`) or of the attitude law override (`law.<mode>.<key>`)
    SetField {
        phase: String,
        /// `orbit.altitude`, `orbit.inclination`, `law.NOMINAL.law`, `law.NOMINAL.axis`, …
        path: String,
        #[arg(allow_hyphen_values = true)]
        value: String,
        #[command(flatten)]
        edit: EditOpts,
    },
    /// Remove one value of the orbit or attitude law override
    UnsetField {
        phase: String,
        path: String,
        #[command(flatten)]
        edit: EditOpts,
    },
    /// Copy the design orbit (conditions/orbit.toml) into the phase as its orbit override (replaces the current one); edit the values with `set-field` afterwards
    CopyOrbit {
        phase: String,
        #[command(flatten)]
        edit: EditOpts,
    },
    /// Remove the whole orbit override of a phase (the design orbit applies again)
    UnsetOrbit {
        phase: String,
        #[command(flatten)]
        edit: EditOpts,
    },
    /// Remove the whole attitude law override of a mode in a phase (the design law applies again);
    /// without a mode, remove the overrides of every mode
    UnsetLaw {
        phase: String,
        mode: Option<String>,
        #[command(flatten)]
        edit: EditOpts,
    },
}

/// `fune phase add|set` (the flags map one to one to `fune_service::dto::PhaseText`)
#[derive(Debug, Args)]
pub struct PhaseArgs {
    pub id: String,
    /// Display name
    #[arg(long)]
    pub label: Option<String>,
    /// Position in the list (an integer; phases are listed by order, then ID)
    #[arg(long, allow_hyphen_values = true)]
    pub order: Option<String>,
    /// Condition that starts the phase (free text)
    #[arg(long)]
    pub start: Option<String>,
    /// Condition that ends the phase (free text)
    #[arg(long)]
    pub end: Option<String>,
    /// Duration (e.g. `"30 d"`)
    #[arg(long)]
    pub duration: Option<String>,
    /// Modes used in the phase (comma-separated)
    #[arg(long)]
    pub modes: Option<String>,
    /// Configuration used by cases in this phase (omit to clear on set)
    #[arg(long)]
    pub configuration: Option<String>,
    /// Orbit or attitude law override value as `PATH=VALUE` (repeatable; PATH and VALUE are what `set-field` takes, for example
    /// `orbit.altitude="550 km"` or `law.NOMINAL.law=nadir_pointing`). Any `orbit.*` replaces the whole orbit override and any `law.*`
    /// replaces the whole attitude law override, in the same edit as the heading fields
    #[arg(long = "field", value_name = "PATH=VALUE", allow_hyphen_values = true)]
    pub fields: Vec<String>,
    /// Replace the orbit override with the `--field orbit.*` values (an empty override when none are given).
    /// Without it and without `orbit.*` fields, the current orbit override is kept
    #[arg(long)]
    pub orbit: bool,
    #[command(flatten)]
    pub edit: EditOpts,
}
