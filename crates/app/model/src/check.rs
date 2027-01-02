//! 検証（severity 付きの診断）。**検証はここだけ**（store は構文の誤りだけを `load_diagnostics` に残す）。
//!
//! | 重さ | 例 |
//! |---|---|
//! | error | 単位の解析・次元の不一致、値の型（状態の軸）の不一致、存在しない ID の参照、取付の循環、ID の規則と重複、図の線の経路の形、共有カタログの lock・キャッシュの欠け |
//! | warning | 必須の属性の欠け（Unset）、許可単位の外、値域の外、モードの表に無い部品、配分の超過 |
//! | info | 参考 |
//!
//! 編集（fune-ops の計画）は、適用後にここで新しく増えた error があれば拒む。ops に検証の規則の写しを持たない。

mod budget;
mod catalogs;
mod configurations;
mod defs;
mod ids;
mod joints;
mod launch;
mod laws;
mod maneuvers;
mod modes;
mod moved;
mod parts;
mod phases;
mod placement;
mod requirements;
mod settings;
mod settings_analysis;
mod settings_ground;
mod settings_structure;
mod settings_thermal;
mod sources;
mod system;
mod tables;
mod tools;
mod values;
mod views;

pub use catalogs::FETCH_STATE_CODES;
pub use defs::attribute_def_problems;
pub use modes::WARM_SPARE_DEFAULT_STATES;
pub use placement::placement;

/// 割合の合計を 1 とみなす許容差（デューティ比・モードの時間割合・熱の表面材の面積割合）。解析の側の `sat_analysis::modes::DUTY_TOLERANCE` と
/// 同じ値にする（fune-model は sat-analysis に依存できないので、fune-projection のテストが一致を確かめる）。
pub const SHARE_TOLERANCE: f64 = 1e-9;

/// 大きさ 1 とみなす許容差（方向ベクトル・姿勢のクォータニオン）。**単位の大きさの判定の基準はここだけ。**
pub const UNIT_NORM_TOLERANCE: f64 = 1e-3;
pub use joints::{JOINT_RANGE_MAX_WIDTH_RAD, JOINT_TRACK_PARALLEL_SIN};
pub use values::{Finding, check_quantity_dimension, check_value_against};

use crate::design::{Design, EntityKey};
use crate::diagnostic::{Diagnostic, Severity};
use crate::target::Target;

/// 設計全体を検証する（読み込み時の診断を含む）。
pub fn check(design: &Design) -> Vec<Diagnostic> {
    let mut ctx = Ctx {
        design,
        out: design.load_diagnostics.clone(),
    };
    defs::check_defs(&mut ctx);
    ids::check_ids(&mut ctx);
    parts::check_parts(&mut ctx);
    joints::check_joints(&mut ctx);
    parts::check_catalog(&mut ctx);
    catalogs::check_shared_catalogs(&mut ctx);
    catalogs::check_local_catalog_paths(&mut ctx);
    modes::check_modes(&mut ctx);
    system::check_nets(&mut ctx);
    system::check_harnesses(&mut ctx);
    system::check_cases(&mut ctx);
    sources::check_sources(&mut ctx);
    maneuvers::check_maneuvers(&mut ctx);
    phases::check_phases(&mut ctx);
    configurations::check_configurations(&mut ctx);
    requirements::check_requirements(&mut ctx);
    tables::check_tables(&mut ctx);
    views::check_views(&mut ctx);
    budget::check_budget(&mut ctx);
    let entries = design.setting_entries();
    settings::check_conditions(&mut ctx, &entries);
    settings_ground::check_ground_stations(&mut ctx, &entries);
    tools::check_tools(&mut ctx, &entries);
    launch::check_launch(&mut ctx);
    settings_analysis::check_analysis(&mut ctx, &entries);
    moved::check_moved_settings(&mut ctx, &entries);
    settings::check_materials(&mut ctx);
    ctx.out
}

/// 診断を集める文脈。
pub(crate) struct Ctx<'a> {
    pub design: &'a Design,
    pub out: Vec<Diagnostic>,
}

impl Ctx<'_> {
    /// 診断を位置と対象付きで足す。
    pub fn report(
        &mut self,
        severity: Severity,
        code: &str,
        entity: &EntityKey,
        keys: &[&str],
        target: Option<Target>,
        message: impl Into<String>,
    ) {
        let loc = self.design.source_map.locate(entity, keys);
        let mut d = Diagnostic::new(severity, code, message).at(loc);
        d.target = target;
        self.out.push(d);
    }

    /// error を足す。
    pub fn error(
        &mut self,
        code: &str,
        entity: &EntityKey,
        keys: &[&str],
        target: Option<Target>,
        message: impl Into<String>,
    ) {
        self.report(Severity::Error, code, entity, keys, target, message);
    }

    /// warning を足す。
    pub fn warning(
        &mut self,
        code: &str,
        entity: &EntityKey,
        keys: &[&str],
        target: Option<Target>,
        message: impl Into<String>,
    ) {
        self.report(Severity::Warning, code, entity, keys, target, message);
    }

    /// info（情報）を足す。結果の判定には影響しない。
    pub fn info(
        &mut self,
        code: &str,
        entity: &EntityKey,
        keys: &[&str],
        target: Option<Target>,
        message: impl Into<String>,
    ) {
        self.report(Severity::Info, code, entity, keys, target, message);
    }
}
