//! 引数の定義（clap）。コマンド体系は `fune <名詞> <動詞>` と、よく使うものの短縮。

mod configurations;
mod defs;
mod geometry;
mod ground;
mod links;
mod nouns;
mod orbit;
mod phases;
mod records;
mod report;
mod requirements;
mod skill;
mod tables;
mod thermal;

pub use configurations::{ConfigurationArgs, ConfigurationCmd};
pub use defs::{AttrAddArgs, AttrCmd, KindAddArgs, KindCmd};
pub use geometry::{GeometryCmd, GeometryExportArgs, GeometryShapeArgs};
pub use ground::GroundCmd;
pub use links::{LinkCmd, ProjectCmd};
pub use nouns::{
    AcknowledgedCmd, JointArgs, ModeCmd, ModeViewOpts, NetArgs, NetCmd, NetSetArgs, PartCmd,
    PlaceArgs, SequenceCmd, SetArgs, SettingCmd, ViewCmd,
};
pub use orbit::OrbitCmd;
pub use phases::{PhaseArgs, PhaseCmd};
pub use records::{
    CaseArgs, CaseCmd, CatalogCmd, CatalogSourceCmd, HarnessArgs, HarnessCmd, ManeuverArgs,
    ManeuverCmd, PointArgs, SourceArgs, SourceCmd,
};
pub use report::{ReportCmd, ReportExportArgs};
pub use requirements::{RequirementArgs, RequirementCmd};
pub use skill::SkillCmd;
pub use tables::TableCmd;
pub use thermal::ThermalCmd;

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

// `--version` に出す版。beta のビルド（`.github/workflows/beta.yml`）だけが、コミットの入った表示を
// 環境変数で渡す。リリースの表示は版だけにする（`self-update` が取得したバイナリの表示と照合する）。
const DISPLAY_VERSION: &str = match option_env!("FUNE_DISPLAY_VERSION") {
    Some(text) => text,
    None => env!("CARGO_PKG_VERSION"),
};

/// Read and write satellite design data from the CLI and run analyses.
#[derive(Debug, Parser)]
#[command(name = "fune", version = DISPLAY_VERSION, about, propagate_version = true)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalOpts,
    #[command(subcommand)]
    pub command: Command,
}

/// Options available on every command.
#[derive(Debug, Args)]
pub struct GlobalOpts {
    /// Project location (the directory with fune.toml, or one below it)
    #[arg(
        short = 'C',
        long = "dir",
        global = true,
        default_value = ".",
        value_name = "DIR"
    )]
    pub dir: PathBuf,
    /// Print machine-readable JSON
    #[arg(long, global = true)]
    pub json: bool,
    /// Whether to use colour (auto is plain with NO_COLOR or when output is not a terminal)
    #[arg(long, global = true, value_enum, default_value_t = ColorChoice::Auto)]
    pub color: ColorChoice,
}

/// Colour choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorChoice {
    Auto,
    Always,
    Never,
}

/// Options shared by the editing commands.
#[derive(Debug, Args, Default, Clone)]
pub struct EditOpts {
    /// Show the diff of the files that would change, without writing
    #[arg(long)]
    pub dry_run: bool,
    /// Do not write if the design has changed since this revision (exit code 3 on conflict)
    #[arg(long, value_name = "REV")]
    pub base_revision: Option<String>,
}

/// Subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a new project
    ///
    /// With DIR, creates that directory (parents included) and the project inside it; the project name is the last part of DIR.
    /// Without DIR, creates the project in the current directory (or in -C <dir>); the name is the directory's name.
    /// --name sets the project name in either form. An existing directory is used unless it already has fune.toml.
    /// With --demo, creates the demo 6U satellite bundled into this binary instead of an empty project (the same files as fixtures/demo-6u in the repository). It keeps its own project name, so --name cannot be combined with it, and it refuses to write if fune.toml or any file it would write already exists.
    /// Examples: fune init sample | fune init | fune init --name mysat | fune init path/to/sample --name mysat | fune init my-demo --demo
    Init {
        /// Directory to create the project in (default: the current directory)
        // 全体の `-C`（id は `dir`）と衝突しないよう、フィールド名は `directory` にする
        #[arg(value_name = "DIR")]
        directory: Option<PathBuf>,
        /// Project name (default: the name of the directory)
        #[arg(long, value_name = "NAME", conflicts_with = "demo")]
        name: Option<String>,
        /// Create the bundled demo 6U satellite instead of an empty project
        #[arg(long)]
        demo: bool,
    },
    /// Check the design data (exit code 1 on errors)
    Check {
        /// Treat warnings as errors
        #[arg(long)]
        deny_warnings: bool,
    },
    /// Start the GUI (a local HTTP server) and open it in the browser
    ///
    /// By default the API requires a fresh launch token. Set FUNE_GUI_TOKEN to a fixed URL-safe
    /// token for development or scripts. API clients use Authorization: Bearer <token>.
    ///
    /// The API can write design files, so requests whose Host header is not on the allow list are rejected with 403 (host_not_allowed)
    /// (a DNS rebinding defence). Allowed: localhost, 127.0.0.1, [::1] (any port),
    /// the IP given to --host unless it is 0.0.0.0, and names added with --allow-host.
    /// Example (over a VPN): fune gui --host 0.0.0.0 --allow-host 100.64.0.1 --no-open
    Gui {
        /// Port to listen on (default 3000; when it is in use and --port is not given, the next free port is used)
        #[arg(long)]
        port: Option<u16>,
        /// Address to listen on (default 127.0.0.1; 0.0.0.0 for all interfaces)
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Name or IP to allow as the Host header (repeatable; e.g. 100.64.0.1, my-pc.example.net)
        #[arg(long = "allow-host", value_name = "NAME")]
        allow_host: Vec<String>,
        /// Do not open the browser
        #[arg(long)]
        no_open: bool,
        /// Disable GUI token authentication (any client that can reach the API can read and edit the project)
        #[arg(long)]
        no_token: bool,
    },
    /// Project overview
    Status,
    /// Parts
    #[command(subcommand)]
    Part(PartCmd),
    /// Set a value (e.g. `fune set RW_X.mass "620 g" --source em_test`)
    Set(SetArgs),
    /// Show a value (e.g. `fune get RW_X.power --state on`)
    Get {
        path: String,
        #[arg(long)]
        state: Option<String>,
    },
    /// Remove an overridden value and revert to the catalog value (also removes one field of an analysis case: `fune unset cases.<ID>.<field>`)
    Unset {
        path: String,
        #[command(flatten)]
        edit: EditOpts,
    },
    /// Attribute definitions
    #[command(subcommand)]
    Attr(AttrCmd),
    /// Kind definitions
    #[command(subcommand)]
    Kind(KindCmd),
    /// Operating modes
    #[command(subcommand)]
    Mode(ModeCmd),
    /// Thermal couplings, outer-surface coatings and coatings (read; edit with `fune set|unset analysis.thermal.…`)
    #[command(subcommand)]
    Thermal(ThermalCmd),
    /// Named mode sequences of the power analysis (analysis/power.toml)
    #[command(subcommand)]
    Sequence(SequenceCmd),
    /// Acknowledged geometry findings: overlaps and plume/field-of-view hits that are known box artefacts (analysis/structure.toml)
    #[command(subcommand)]
    Acknowledged(AcknowledgedCmd),
    /// Nets (electrical connections)
    #[command(subcommand)]
    Net(NetCmd),
    /// Settings (conditions/, analysis/, budget/)
    #[command(subcommand)]
    Setting(SettingCmd),
    /// Catalog items (catalog/)
    #[command(subcommand)]
    Catalog(CatalogCmd),
    /// Analysis cases (cases/)
    #[command(subcommand)]
    Case(CaseCmd),
    /// Source register (sources/)
    #[command(subcommand)]
    Source(SourceCmd),
    /// Harness segments (harness/)
    #[command(subcommand)]
    Harness(HarnessCmd),
    /// Maneuvers (maneuvers/)
    #[command(subcommand)]
    Maneuver(ManeuverCmd),
    /// Mission phases (phases/)
    #[command(subcommand)]
    Phase(PhaseCmd),
    /// Orbits as the orbit viewer draws them (read only)
    #[command(subcommand)]
    Orbit(OrbitCmd),
    /// Configurations: named overlays of part poses, e.g. stowed and deployed (configurations/)
    #[command(subcommand)]
    Configuration(ConfigurationCmd),
    /// Tables of states: orbits designed elsewhere (tables/)
    #[command(subcommand)]
    Table(TableCmd),
    /// Ground stations (conditions/ground/)
    #[command(subcommand)]
    Ground(GroundCmd),
    /// Communication links (`[link.<name>]` in analysis/comm.toml)
    #[command(subcommand)]
    Link(LinkCmd),
    /// Project settings (`[project]` in fune.toml)
    #[command(subcommand)]
    Project(ProjectCmd),
    /// Requirements (requirements/) and the compliance table
    #[command(subcommand)]
    Requirement(RequirementCmd),
    /// Diagram layout (node positions of the system diagrams)
    #[command(subcommand)]
    View(ViewCmd),
    /// Units
    #[command(subcommand)]
    Units(UnitsCmd),
    /// Format the design files (`fune fmt`, `fune fmt --check`)
    Fmt {
        /// Report the files that need formatting without rewriting them (exit code 1 if any)
        #[arg(long)]
        check: bool,
    },
    /// List the edit history that `fune undo` and `fune redo` use (oldest first)
    History,
    /// Undo the last edit (restores the files the edit changed; refused if they changed since)
    Undo,
    /// Redo the edit that was undone
    Redo,
    /// Run an analysis (`fune analyze ls`, `fune analyze power.energy_balance`, `fune analyze tools.<ID>` for your own). Exit code 1 if an input is missing, the run fails or a check is a violation
    Analyze(AnalyzeArgs),
    /// Your own analyses in Python or another language (`tools/<ID>/`)
    #[command(subcommand)]
    Tool(ToolCmd),
    /// Budgets (mass / power / data)
    Budget {
        kind: String,
        /// Analysis case ID (cases/<ID>.toml); power and data volume are counted from the case's mode only
        #[arg(long)]
        case: Option<String>,
        /// Apply unsaved edits (a JSON file of Ops, or `-` for stdin) without writing, then count
        #[arg(long)]
        ops: Option<PathBuf>,
    },
    /// Report export: tables and figures for a Typst design document
    #[command(subcommand)]
    Report(ReportCmd),
    /// Geometry of the parts: export it as tool-neutral JSON, or check a shape file
    #[command(subcommand)]
    Geometry(GeometryCmd),
    /// External data (DE440 ephemeris, space weather)
    #[command(subcommand)]
    Data(DataCmd),
    /// Replace this fune binary with the latest release (or a given version)
    ///
    /// Downloads the release archive from GitHub, verifies its SHA-256, checks that the new binary reports the expected
    /// version, and swaps it in place of the running binary. Needs curl and tar. Works outside a project.
    #[command(disable_version_flag = true)]
    SelfUpdate {
        /// Only report the current and latest versions; change nothing
        #[arg(long)]
        check: bool,
        /// Install exactly this version (major.minor.patch), even if it is older or the same as the current one
        #[arg(long, value_name = "VERSION")]
        version: Option<String>,
    },
    /// Agent skill: show or install the instructions that teach an AI agent to use fune
    #[command(subcommand)]
    Skill(SkillCmd),
    /// Apply Op JSON (the same form the GUI uses)
    Apply {
        /// JSON file of an array of Ops (`-` for stdin)
        file: PathBuf,
        #[command(flatten)]
        edit: EditOpts,
    },
}

/// `fune units …`
#[derive(Debug, Subcommand)]
pub enum UnitsCmd {
    /// List units
    Ls {
        #[arg(long)]
        dimension: Option<String>,
    },
    /// Parse an input string (e.g. `fune units parse "18 mN*m*s"`)
    Parse {
        input: String,
        #[arg(long)]
        dimension: Option<String>,
    },
    /// Format SI values for display (e.g. `fune units format 2.213e10 --dimension Information`)
    Format {
        /// SI values (one or more)
        #[arg(required = true, allow_negative_numbers = true)]
        values: Vec<f64>,
        #[arg(long)]
        dimension: String,
        /// Unit to use (e.g. `Mbit`)
        #[arg(long)]
        unit: Option<String>,
    },
}

/// `fune data …`
#[derive(Debug, Subcommand)]
pub enum DataCmd {
    /// State of the cached data
    Status,
    /// Fetch data into the cache (e.g. `fune data fetch de440` (needs gh), `fune data fetch space_weather` (needs curl), `fune data fetch radiation` for the trapped-radiation data set)
    Fetch {
        id: String,
        /// Install from a directory that holds the files (named as in the release) instead of fetching; size and SHA-256 are checked as for a fetch
        #[arg(long)]
        from: Option<std::path::PathBuf>,
    },
    /// Look up space weather (F10.7, Ap) for a date (e.g. `fune data space-weather 2003-10-29`)
    SpaceWeather {
        /// ISO 8601 epoch (a date alone is fine)
        date: String,
        /// Solar activity to use outside the table range (low, moderate, high; default moderate)
        #[arg(long)]
        activity: Option<String>,
    },
}

/// `fune tool …`
#[derive(Debug, Subcommand)]
pub enum ToolCmd {
    /// List your own analyses, with their approval and the results that are kept
    Ls,
    /// Create the folder `tools/<ID>/` with an example that runs, to write your own calculation in
    New {
        /// The folder name in `tools/`, which is also the name of the analysis (`tools.<ID>`)
        id: String,
        /// Write it in Rust instead of Python
        #[arg(long)]
        rust: bool,
    },
    /// Copy a Python script (`.py`) or an executable you already have into a new folder `tools/<ID>/`
    Add {
        /// The file to copy
        file: PathBuf,
        /// The folder name in `tools/` (default: the name of the file without its extension)
        #[arg(long)]
        id: Option<String>,
    },
    /// Allow the code of an analysis to run on this computer, as it is now
    ///
    /// The code runs with your permissions, so read it first. The approval covers the contents of the folder at this moment:
    /// after any change it has to be given again. It is recorded outside the project, for you on this computer only.
    /// Nothing is run; `fune analyze tools.<ID>` runs it.
    Approve {
        /// The folder name in `tools/`
        id: String,
    },
}

/// `fune analyze`
#[derive(Debug, Args)]
pub struct AnalyzeArgs {
    /// `ls` or an analysis ID (e.g. `power.energy_balance`, `tools.<ID>` for your own analysis)
    pub target: String,
    /// Analysis case
    #[arg(long)]
    pub case: Option<String>,
    /// Configuration to use when building input from the design
    #[arg(long)]
    pub configuration: Option<String>,
    /// JSON file that supplies the whole input (not built from the design data)
    #[arg(long)]
    pub input: Option<PathBuf>,
    /// Apply unsaved edits (a JSON file of Ops, or `-` for stdin) without writing, then analyze
    #[arg(long)]
    pub ops: Option<PathBuf>,
    /// Also return the heavy optional output of the analysis (for example the mode shapes of `structure.modal_fem`) as `detail` in `--json`; analyses without one ignore it
    #[arg(long)]
    pub detail: bool,
    /// Your own analyses (`tools.<ID>`) only: approve the code as it is now, then run it. Read the code first
    #[arg(long)]
    pub approve: bool,
    /// Your own analyses (`tools.<ID>`) only: run the code even if there is a result for the same inputs and code
    #[arg(long)]
    pub rerun: bool,
}
