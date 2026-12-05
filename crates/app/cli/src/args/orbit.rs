//! 軌道のサブコマンド（`fune orbit …`。読み取りだけ。軌道の値は `fune set conditions.orbit.<key>`・`fune phase set-field`）。

use clap::Subcommand;

/// `fune orbit ...` (orbits as drawn by the orbit viewer; to change a value use `fune set conditions.orbit.<key> …` or `fune phase set-field`)
#[derive(Debug, Subcommand)]
pub enum OrbitCmd {
    /// Show the data of the orbit viewer: for each phase the sampled orbit, ground track and eclipses, plus the maneuver and flyby marks,
    /// the bodies to draw, the ground stations and which views make sense (`--json` prints the whole view, the same as `GET /orbit/view`)
    View,
}
