//! この文脈で読める形態の解決済み設計と、解決できない参照の対象。

use super::Context;
use crate::configuration_policy::{ConfigurationSource, is_launch_analysis};
use crate::missing::MissingInputs;
use crate::unread;
use fune_model::Target;
use fune_model::path::SettingPath;

impl<'a> Context<'a> {
    /// 指定した解析の形態で読む文脈。
    pub(crate) fn for_analysis(&self, id: &str, explicit: Option<&'a str>) -> Self {
        Self { ..*self }.select_configuration(is_launch_analysis(id), explicit)
    }

    /// 形態 `id`（`None` は基準）を明示した文脈。設計を見せる側（部品の一覧）が、解析と同じ読み方で形態の姿勢と関節を読むのに使う。
    pub fn in_configuration(&self, id: Option<&str>) -> Self {
        let id = id.and_then(|id| self.design.configurations.get_key_value(id));
        Self { ..*self }.select_configuration(false, id.map(|(id, _)| id.as_str()))
    }

    /// 別のケースを使う文脈も基準から解決する。実行時に明示した形態と記録先は引き継ぐ。
    pub(crate) fn for_case(&self, id: &str, case: Option<&str>) -> Result<Self, MissingInputs> {
        let explicit = self.explicit_configuration();
        Ok(Self::new(self.design, self.base, case)?
            .select_configuration(is_launch_analysis(id), explicit)
            .with_reads(self.reads)
            .with_propagation(self.propagation))
    }

    /// 実行時に明示した形態（あれば）。
    pub(super) fn explicit_configuration(&self) -> Option<&'a str> {
        self.configuration
            .filter(|(_, source)| *source == ConfigurationSource::Explicit)
            .map(|(id, _)| id)
    }

    /// 解析が実際に使う形態と選択元。
    pub(crate) fn configuration(&self) -> Option<(&'a str, ConfigurationSource)> {
        self.configuration
            .filter(|(id, _)| self.design.configurations.contains_key(*id))
    }

    /// 形態の選択元の欄の対象（明示した形態、打ち上げ条件の `configuration`、フェーズの `configuration`）。選択が無ければ `None`。
    fn selection_target(&self) -> Option<Target> {
        let (id, source) = self.configuration?;
        match source {
            ConfigurationSource::Explicit => Some(Target::configuration(id, None)),
            ConfigurationSource::Launch => {
                Some(SettingPath::conditions(&["launch", "configuration"]).into())
            }
            ConfigurationSource::Phase => self
                .phase()
                .map(|p| Target::phase(p.id.as_str(), Some("configuration"))),
        }
    }

    /// 形態の選択に使った欄を読み出しの記録に残す（記録先が無ければ何もしない）。選択は入力を変えるので、読んだものとして数える。
    pub(super) fn note_configuration_choice(&self) {
        if self.launch_analysis && self.explicit_configuration().is_none() {
            self.launch_settings();
        }
        if let Some(target) = self.selection_target() {
            self.note(target);
        } else if !self.launch_analysis {
            // フェーズのファイルが読めなければ、そこに書かれた形態も分からない
            self.note_unread_phase();
        }
    }

    /// 区間ごとにフェーズを切り替えた文脈（`in_phase`）で、フェーズが指す形態が未定義なら `m` に記録する
    /// （入口の `require_configuration` はケースのフェーズだけを見るので、区間ごとの解析がこれを呼ぶ）。
    pub(crate) fn require_configuration_in(&self, m: &mut MissingInputs) {
        if let Err(more) = self.require_configuration() {
            m.extend(more);
        }
    }

    /// 無効な選択を、不足入力として選択元の欄に結び付ける。
    pub(crate) fn require_configuration(&self) -> Result<(), MissingInputs> {
        let Some((id, _)) = self.configuration else {
            return Ok(());
        };
        if self.configuration().is_some() {
            return Ok(());
        }
        let Some(selected_by) = self.selection_target() else {
            return Err(MissingInputs::new());
        };
        let reason = format!("Configuration `{id}` is not defined");
        let configuration = Target::configuration(id, None);
        Err(unread::absent(
            self.design,
            &configuration,
            selected_by,
            &reason,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fune_store::{FileSet, read::design_of};

    /// 入れ子のケースが形態を切り替えるとき、基準の解決結果から引き直す。
    #[test]
    fn nested_cases_select_from_base_and_keep_explicit_selection() {
        let mut files = FileSet::new();
        files.insert("fune.toml", "[project]\nname = \"Test\"\n");
        for id in ["STOWED", "DEPLOYED"] {
            files.insert(
                format!("configurations/{id}.toml"),
                "label = \"Configuration\"\n",
            );
            files.insert(
                format!("phases/{id}.toml"),
                format!("configuration = \"{id}\"\n"),
            );
            files.insert(format!("cases/{id}.toml"), format!("phase = \"{id}\"\n"));
        }
        let design = design_of(&files);
        let base = fune_model::resolve(&design);
        let id = "power.energy_balance";
        let stowed = Context::new(&design, &base, Some("STOWED")).unwrap();
        assert!(std::ptr::eq(
            stowed.resolved,
            &base.configurations["STOWED"]
        ));
        let nested = stowed.for_case(id, Some("DEPLOYED")).unwrap();
        assert!(std::ptr::eq(
            nested.resolved,
            &base.configurations["DEPLOYED"]
        ));
        assert!(std::ptr::eq(
            nested.for_case(id, None).unwrap().resolved,
            &base
        ));
        let explicit = stowed.for_analysis(id, Some("STOWED"));
        assert!(std::ptr::eq(
            explicit.for_case(id, Some("DEPLOYED")).unwrap().resolved,
            stowed.resolved
        ));
    }

    /// `in_phase` は実行時に明示した形態を保ち、そうでなければそのフェーズの形態で選び直す（打ち上げ向けの解析は打ち上げ条件のまま）。
    #[test]
    fn in_phase_keeps_explicit_selection_and_follows_the_phase_otherwise() {
        let mut files = FileSet::new();
        files.insert("fune.toml", "[project]\nname = \"Test\"\n");
        for id in ["STOWED", "DEPLOYED"] {
            files.insert(
                format!("configurations/{id}.toml"),
                "label = \"Configuration\"\n",
            );
            files.insert(
                format!("phases/{id}.toml"),
                format!("configuration = \"{id}\"\n"),
            );
        }
        files.insert("conditions/launch.toml", "configuration = \"STOWED\"\n");
        let design = design_of(&files);
        let base = fune_model::resolve(&design);
        let phase = &design.phases["DEPLOYED"];
        let ctx = Context::bare(&design, &base);
        // 打ち上げ向けでない解析: フェーズの形態
        let c = ctx.for_analysis("orbit.geometry", None).in_phase(phase);
        assert!(std::ptr::eq(c.resolved, &base.configurations["DEPLOYED"]));
        assert_eq!(c.configuration().unwrap().1, ConfigurationSource::Phase);
        // 明示は保つ
        let c = ctx
            .for_analysis("orbit.geometry", Some("STOWED"))
            .in_phase(phase);
        assert!(std::ptr::eq(c.resolved, &base.configurations["STOWED"]));
        // 打ち上げ向けの解析: 打ち上げ条件のまま
        let launch = fune_analysis_launch_id();
        let c = ctx.for_analysis(launch, None).in_phase(phase);
        assert!(std::ptr::eq(c.resolved, &base.configurations["STOWED"]));
        assert_eq!(c.configuration().unwrap().1, ConfigurationSource::Launch);
    }

    fn fune_analysis_launch_id() -> &'static str {
        use sat_analysis::spec::Analysis;
        sat_analysis::structure::LaunchFit::ID
    }
}
