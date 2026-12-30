//! 形状データの書き出しのサブコマンド（`fune geometry …`）。

use clap::{Args, Subcommand};
use std::path::PathBuf;

/// `fune geometry …`
#[derive(Debug, Subcommand)]
pub enum GeometryCmd {
    /// Write the shape, placement, mass, heat and surface optics of every part as a JSON document
    ///
    /// The document is independent of any CAD or analysis tool: SI units, positions and orientations in the body frame.
    /// Envelopes and masses that are not written, and values that cannot be read, are listed in `missing`. The format is
    /// provisional (version 0) and may change. Nothing in the design changes.
    Export(GeometryExportArgs),
    /// Check a shape file of the design (`shapes/<name>.glb`), or copy it out with `--out`
    ///
    /// A part names its shape file in the attribute `shape_file`. The 3D view draws it; the analyses do not use it.
    Shape(GeometryShapeArgs),
}

/// `fune geometry export`
#[derive(Debug, Args)]
pub struct GeometryExportArgs {
    /// Write to this file instead of standard output (not a file of the design)
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
    /// Place the parts as in this configuration (default: the parts' own poses)
    #[arg(long, value_name = "ID")]
    pub configuration: Option<String>,
}

/// `fune geometry shape`
#[derive(Debug, Args)]
pub struct GeometryShapeArgs {
    /// File name in `shapes/`, for example `stt.glb`
    #[arg(value_name = "FILE")]
    pub file: String,
    /// Copy the file here (not to a file of the design)
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
}
