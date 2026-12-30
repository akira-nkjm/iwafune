//! 設定のファイル（`conditions/`・`analysis/`・`budget/policy.toml`）の読み出し。**射影が設定のまとまりを取り出すのはここだけ。**
//! 書かれているのに読み込みが飛ばしたファイル（`Design::unread_setting`）を読もうとしたら、そのファイルを読んだものとして記録する
//! （`malformed` が不足入力にするので、書かれていない設定と同じ既定値では計算しない）。読めたファイルは、読む側が欄ごとに記録する。

use super::Context;
use crate::orbit_central::design_orbit;
use fune_model::design::{
    AnalysisSystem, AocsSettings, BudgetPolicy, CdhSettings, CommSettings, CommonSettings,
    GroundStationSettings, LaunchSettings, OrbitSettings, PowerSettings, PropulsionSettings,
    StructureSettings, ThermalSettings,
};
use fune_model::path::SettingPath;
use std::collections::BTreeMap;

/// `analysis/<系>.toml` の読み出し（系ごとに 1 つ）。
macro_rules! analysis_files {
    ($($(#[$doc:meta])* $name:ident: $field:ident, $system:ident => $settings:ty;)+) => {
        impl<'a> Context<'a> {
            $(
                $(#[$doc])*
                pub fn $name(&self) -> Option<&'a $settings> {
                    self.file(
                        AnalysisSystem::$system.setting_path(),
                        self.design.analysis.$field.as_ref(),
                    )
                }
            )+
        }
    };
}

analysis_files! {
    /// `analysis/power.toml`（無ければ `None`）。
    power_settings: power, Power => PowerSettings;
    /// `analysis/aocs.toml`（無ければ `None`）。
    aocs_settings: aocs, Aocs => AocsSettings;
    /// `analysis/cdh.toml`（無ければ `None`）。
    cdh_settings: cdh, Cdh => CdhSettings;
    /// `analysis/comm.toml`（無ければ `None`）。
    comm_settings: comm, Comm => CommSettings;
    /// `analysis/thermal.toml`（無ければ `None`）。
    thermal_settings: thermal, Thermal => ThermalSettings;
    /// `analysis/structure.toml`（無ければ `None`）。
    structure_settings: structure, Structure => StructureSettings;
    /// `analysis/propulsion.toml`（無ければ `None`）。
    propulsion_settings: propulsion, Propulsion => PropulsionSettings;
}

impl<'a> Context<'a> {
    /// ファイル `file` から読んだ値 `value`。ファイルが読めなかったなら、読んだものとして記録する。
    fn file<T>(&self, file: SettingPath, value: T) -> T {
        if self.is_unread(&file) {
            self.note(file);
        }
        value
    }

    /// 設定 `path` を書くファイルが、読めずに飛ばされたか。
    pub(crate) fn is_unread(&self, path: &SettingPath) -> bool {
        self.design.unread_setting(path).is_some()
    }

    /// ケースを選ばずに既定ケースを使う解析 `id` なら、既定ケースを書くファイル（`analysis/common.toml`）を読む
    /// （読めなければ記録に残り、既定ケースなしの条件で計算しない）。
    pub(crate) fn read_default_case(&self, id: &str) {
        if self.case.is_none() && crate::case_policy::uses_default_case(id) {
            self.common_settings();
        }
    }

    /// `analysis/common.toml`（無ければ `None`）。
    pub fn common_settings(&self) -> Option<&'a CommonSettings> {
        self.file(
            SettingPath::analysis_common(),
            self.design.analysis.common.as_ref(),
        )
    }

    /// `conditions/launch.toml`（無ければ `None`）。
    pub fn launch_settings(&self) -> Option<&'a LaunchSettings> {
        self.file(
            SettingPath::conditions(&["launch"]),
            self.design.conditions.launch.as_ref(),
        )
    }

    /// 設計の軌道（`conditions/orbit.toml`）。効いている軌道は [`Context::orbit_settings`]。
    pub(super) fn design_orbit_settings(&self) -> Option<&'a OrbitSettings> {
        self.file(
            SettingPath::conditions(&["orbit"]),
            design_orbit(self.design),
        )
    }

    /// すべての地上局（`conditions/ground/<ID>.toml`）。読めなかった局があれば、それも読んだものとして記録する。
    pub fn all_stations(&self) -> &'a BTreeMap<String, GroundStationSettings> {
        let ground = SettingPath::conditions(&["ground"]);
        for (file, _) in self.design.unread_settings() {
            if file.scope == ground.scope && file.segments.starts_with(&ground.segments) {
                self.note(file.clone());
            }
        }
        &self.design.conditions.ground
    }

    /// 地上局 `id` の設定（無ければ `None`）。
    pub fn station_settings(&self, id: &str) -> Option<&'a GroundStationSettings> {
        self.file(
            SettingPath::conditions(&["ground", id]),
            self.design.conditions.ground.get(id),
        )
    }

    /// マージンの方針（`budget/policy.toml`。無ければ既定の方針）。
    pub fn policy(&self) -> &'a BudgetPolicy {
        self.file(SettingPath::budget(&["policy"]), &self.design.budget.policy)
    }
}
