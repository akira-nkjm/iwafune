//! 書かれているのに、読み込みがファイルごと飛ばした設定（`conditions/`・`analysis/`・`budget/`。構文の誤りか、知らないキーなど形の誤り）。
//! 設定の値は空のままなので、**書かれていない設定（ファイルが無い）と区別するのはここだけ**。元は読み込みの診断（`load_diagnostics`）。

use super::Design;
use crate::diagnostic::Diagnostic;
use crate::path::{ParamPath, SettingPath, SettingScope};
use crate::target::Target;

/// TOML として読めないファイルの診断のコード。
pub const TOML_SYNTAX: &str = "toml.syntax";
/// キーか値の形が合わず、読み込みが飛ばしたファイルの診断のコード。
pub const TOML_SCHEMA: &str = "toml.schema";

impl Design {
    /// 読めなかった設定のファイル（そのファイルが書く設定のパスと、理由の診断）。
    pub fn unread_settings(&self) -> impl Iterator<Item = (&SettingPath, &Diagnostic)> {
        self.load_diagnostics
            .iter()
            .filter_map(|d| match &d.target {
                Some(Target::Param(ParamPath::Setting(file)))
                    if d.code == TOML_SYNTAX || d.code == TOML_SCHEMA =>
                {
                    Some((file, d))
                }
                _ => None,
            })
    }

    /// 設定 `path` を書くファイルが読めなかったなら、そのファイルのパスと理由。
    pub fn unread_setting(&self, path: &SettingPath) -> Option<(&SettingPath, &Diagnostic)> {
        self.unread_settings().find(|(file, _)| holds(file, path))
    }
}

/// 設定のファイル `file`（`analysis.power` など）が、設定 `path` を持つか。
/// `budget` は `budget/allocation.toml` だけを指す（`budget.policy` は別のファイル）。
fn holds(file: &SettingPath, path: &SettingPath) -> bool {
    let is_policy = |p: &SettingPath| p.segments.first().is_some_and(|s| s == "policy");
    file.scope == path.scope
        && path.segments.starts_with(&file.segments)
        && (file.scope != SettingScope::Budget || is_policy(file) == is_policy(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unread(file: SettingPath, code: &str) -> Design {
        Design {
            load_diagnostics: vec![Diagnostic::error(code, "test").with_target(file)],
            ..Design::default()
        }
    }

    #[test]
    fn a_file_holds_only_its_own_settings() {
        let d = unread(SettingPath::analysis(&["power"]), TOML_SCHEMA);
        assert!(
            d.unread_setting(&SettingPath::analysis(&["power", "orbits"]))
                .is_some()
        );
        assert!(
            d.unread_setting(&SettingPath::analysis(&["thermal"]))
                .is_none()
        );
        let allocation = unread(SettingPath::budget(&[]), TOML_SYNTAX);
        assert!(
            allocation
                .unread_setting(&SettingPath::budget(&["mass"]))
                .is_some()
        );
        assert!(
            allocation
                .unread_setting(&SettingPath::budget(&["policy", "growth"]))
                .is_none()
        );
        let policy = unread(SettingPath::budget(&["policy"]), TOML_SCHEMA);
        assert!(policy.unread_setting(&SettingPath::budget(&[])).is_none());
    }

    /// ファイルを飛ばさない診断（改名したキーの警告など）は数えない。
    #[test]
    fn a_warning_about_a_file_that_was_read_does_not_count() {
        let d = unread(SettingPath::analysis(&["power"]), "toml.renamed_key");
        assert_eq!(d.unread_settings().count(), 0);
    }
}
