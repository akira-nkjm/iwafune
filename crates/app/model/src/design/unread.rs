//! 書かれているのに、読み込みがファイルごと飛ばしたもの（設定・部品・カタログ品・種別・モード・マヌーバ・フェーズ・ケース・形態・`fune.toml` など。
//! 構文の誤りか、知らないキーなど形の誤り）。設計には値も名前も残らないので、**書かれていないもの（ファイルが無い）と区別するのはここだけ**。
//! 元は読み込みの診断（`load_diagnostics`）と、飛ばした部品・カタログ品のファイルから拾った種別（[`UnreadHead`]）。

use super::criteria::{CRITERIA, declared, key_covers};
use super::{BudgetKind, CatalogRef, Design, EntityKey, KindDef, RequirementInput, Verification};
use crate::diagnostic::Diagnostic;
use crate::id::Id;
use crate::path::{ParamPath, SettingPath, SettingScope};
use crate::role::Role;
use crate::target::Target;
use std::collections::BTreeSet;

/// TOML として読めないファイルの診断のコード。
pub const TOML_SYNTAX: &str = "toml.syntax";
/// キーか値の形が合わず、読み込みが飛ばしたファイルの診断のコード。
pub const TOML_SCHEMA: &str = "toml.schema";

/// 飛ばした部品・カタログ品のファイルから、種別を知るためだけに拾ったキー（構文の誤りなら拾えない）。
/// どの計算がその部品を読むはずだったかを絞るのに使い、値としては使わない。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnreadHead {
    pub kind: Option<Id<KindDef>>,
    pub catalog: Option<CatalogRef>,
}

/// 飛ばしたファイルの欄。
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Kept<T> {
    /// 何が書かれているか分からない（構文の誤りか、その欄自身の誤り）
    #[default]
    Unclear,
    Known(T),
}

impl<T> Kept<T> {
    fn value(&self) -> Option<&T> {
        match self {
            Self::Unclear => None,
            Self::Known(v) => Some(v),
        }
    }

    /// 値が `of` に当たるか、分からないので当たるかもしれないか。
    fn may_be(&self, of: impl FnOnce(&T) -> bool) -> bool {
        match self {
            Self::Unclear => true,
            Self::Known(v) => of(v),
        }
    }
}

/// 飛ばした要求のファイルから拾ったもの。どの判定がその要求を基準にするはずだったかと、適合表の文にだけ使う
/// （制約の値は読まない。読めないファイルの値を基準にしないため）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnreadRequirement {
    pub label: Option<String>,
    pub statement: Option<String>,
    pub statement_en: Option<String>,
    pub verify: UnreadVerification,
    pub input: Kept<Option<RequirementInput>>,
    /// この確かめる先（解析かバジェット）の基準にはしない（[`Design::judging`] が入れる）
    pub not_for: Option<Verification>,
}

/// 飛ばした要求の確かめる先（[`Verification`]）。読めない欄があっても、残りの欄は分かる。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnreadVerification {
    pub analysis: Kept<Option<String>>,
    pub check: Kept<Option<String>>,
    pub budget: Kept<Option<BudgetKind>>,
}

impl UnreadVerification {
    /// どの欄も分かっているときの確かめる先。
    pub fn known(v: Verification) -> Self {
        Self {
            analysis: Kept::Known(v.analysis),
            check: Kept::Known(v.check),
            budget: Kept::Known(v.budget),
        }
    }

    /// 分かっている欄だけの確かめる先（表示用。分からない欄は空）。
    pub fn to_known(&self) -> Verification {
        Verification {
            analysis: self.analysis.value().cloned().flatten(),
            check: self.check.value().cloned().flatten(),
            budget: self.budget.value().copied().flatten(),
        }
    }
}

impl Design {
    /// 読めなかった要求のうち、バジェット `kind` の上限を決めるかもしれないもの。
    pub fn unread_budget_limits(&self, kind: BudgetKind) -> Vec<Target> {
        self.unread_requirements_with(|r| {
            r.verify.budget.may_be(|b| *b == Some(kind))
                && r.not_for.as_ref().is_none_or(|n| n.budget != Some(kind))
        })
    }

    /// 読めなかった要求のうち、解析 `analysis` の判定 `key` の基準になるかもしれないもの（[`Design::criterion`] と同じ当て方）。
    pub fn unread_criteria(&self, analysis: &str, key: &str) -> Vec<Target> {
        if declared(analysis, key).is_none() {
            return Vec::new();
        }
        self.unread_requirements_with(|r| {
            let is_this = |a: &Option<String>| a.as_deref() == Some(analysis);
            let covers = |c: &Option<String>| c.as_deref().is_some_and(|c| key_covers(c, key));
            r.verify.analysis.may_be(is_this)
                && r.verify.check.may_be(covers)
                && !r.not_for.as_ref().is_some_and(|n| is_this(&n.analysis))
        })
    }

    /// 読めなかった要求のうち、解析の入力 `input` を与えるかもしれないもの。
    pub fn unread_inputs(&self, input: RequirementInput) -> Vec<Target> {
        self.unread_requirements_with(|r| r.input.may_be(|i| *i == Some(input)))
    }

    /// 要求の無い基準 `subject`（`Target::Criterion`）を決めるかもしれない、読めなかった要求があるか。
    pub fn may_be_set_by_unread(&self, subject: &str) -> bool {
        if let Some(kind) = subject.strip_prefix("budget/") {
            return kind
                .parse()
                .is_ok_and(|k| !self.unread_budget_limits(k).is_empty());
        }
        if let Some(input) = subject.strip_prefix("input/") {
            return input
                .parse()
                .is_ok_and(|i| !self.unread_inputs(i).is_empty());
        }
        CRITERIA.iter().any(|d| {
            let key = subject.strip_prefix(d.analysis);
            let key = key.and_then(|k| k.strip_prefix('/'));
            key.is_some_and(|k| !self.unread_criteria(d.analysis, k).is_empty())
        })
    }

    /// 要求適合表が、確かめる先 `verify` の要求を、その要求の制約だけで判定するときの設計。読めなかった要求を、同じバジェットの上限や、
    /// 同じ解析の判定の基準にはしない（同じ解析の別の判定の基準は、この要求の判定を変えない）。**別の解析の基準とバジェットの上限は、
    /// 計算の入力として読まれることがあるので残す**（回線余裕の基準を読むデータ量の解析など）。解析の判定全体を確かめる要求（`check` なし）は、
    /// その解析のどの基準にも左右されるので、何も外さない。
    pub fn judging(&self, verify: &Verification) -> Self {
        let mut out = self.clone();
        if verify.budget.is_some() || verify.check.is_some() {
            for r in out.unread_requirements.values_mut() {
                r.not_for = Some(verify.clone());
            }
        }
        out
    }

    fn unread_requirements_with(&self, of: impl Fn(&UnreadRequirement) -> bool) -> Vec<Target> {
        let found = self.unread_requirements.iter().filter(|(_, r)| of(r));
        found.map(|(id, _)| Target::requirement(id, None)).collect()
    }

    /// 読めなかったファイル（そのファイルが書くものと、理由の診断）。同じ ID を別のファイルから読めたものは数えない。
    pub fn unread_files(&self) -> impl Iterator<Item = (&Target, &Diagnostic)> {
        self.load_diagnostics
            .iter()
            .filter(|d| d.code == TOML_SYNTAX || d.code == TOML_SCHEMA)
            .filter_map(|d| Some((d.target.as_ref()?, d)))
            .filter(|(file, _)| match file {
                Target::Part { id } => !self.parts.contains_key(id.as_str()),
                Target::Catalog { id, .. } => !self.catalog.contains_key(id.as_str()),
                _ => true,
            })
    }

    /// 対象 `target` を書くファイルが読めなかったなら、そのファイルが書くものと理由。
    pub fn unread_file(&self, target: &Target) -> Option<(&Target, &Diagnostic)> {
        self.unread_files().find(|(file, _)| writes(file, target))
    }

    /// 読めなかった設定のファイル（そのファイルが書く設定のパスと、理由の診断）。
    pub fn unread_settings(&self) -> impl Iterator<Item = (&SettingPath, &Diagnostic)> {
        self.unread_files().filter_map(|(file, d)| match file {
            Target::Param(ParamPath::Setting(path)) => Some((path, d)),
            _ => None,
        })
    }

    /// 設定 `path` を書くファイルが読めなかったなら、そのファイルのパスと理由。
    pub fn unread_setting(&self, path: &SettingPath) -> Option<(&SettingPath, &Diagnostic)> {
        self.unread_settings().find(|(file, _)| holds(file, path))
    }

    /// 部品 `part` の取付をたどった先の部品の、読めなかったファイル（あれば `part` の機体座標の姿勢が決まらない）。
    pub fn unread_mounts(&self, part: &str) -> Vec<&Target> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::from([part]);
        let mut at = part;
        while let Some(on) = self.parts.get(at).and_then(|p| p.mount.as_ref()) {
            at = on.on.as_str();
            if !seen.insert(at) {
                break;
            }
            out.extend(self.unread_id(&Target::Part { id: at.to_owned() }));
        }
        out
    }

    /// 定義（部品・カタログ品・種別のファイル）が読めなかった部品ごとの、読めなかったファイル。`roles` があれば、そのどれかの役割かもしれない
    /// 部品だけ（種別が分からなければ含める）。
    pub fn unread_parts(&self, roles: Option<&[Role]>) -> Vec<&Target> {
        if self.unread_files().next().is_none() {
            return Vec::new();
        }
        let skipped = self.unread_files().filter_map(|(file, _)| match file {
            Target::Part { id } => Some(id.as_str()),
            _ => None,
        });
        let mut ids: BTreeSet<&str> = skipped.collect();
        ids.extend(self.parts.keys().map(Id::as_str));
        ids.into_iter()
            .filter(|id| roles.is_none_or(|r| self.may_have_role(id, r)))
            .flat_map(|id| self.unread_definition(id))
            .collect()
    }

    fn unread_id(&self, target: &Target) -> Option<&Target> {
        self.unread_file(target).map(|(file, _)| file)
    }

    /// 部品 `part` を組み立てるのに要るのに、読めなかったファイル: 部品と、選んだカタログ品と、種別（継承元を含む）。
    pub fn unread_definition(&self, part: &str) -> Vec<&Target> {
        let (kind, catalog) = self.head_of(part);
        let item = catalog.map(|c| Target::Catalog {
            id: c.to_string(),
            attr: None,
        });
        let own = Target::Part {
            id: part.to_owned(),
        };
        let mut out: Vec<&Target> = [Some(own), item]
            .iter()
            .flatten()
            .filter_map(|t| self.unread_id(t))
            .collect();
        out.extend(kind.and_then(|k| self.unread_kind(k)));
        out
    }

    /// 部品の種別とカタログ品（読めなかったファイルなら [`UnreadHead`] から）。種別は部品の `kind`、無ければカタログ品の `kind`。
    fn head_of(&self, part: &str) -> (Option<&str>, Option<&CatalogRef>) {
        let (kind, catalog) = match self.parts.get(part) {
            Some(p) => (p.kind.as_ref(), p.catalog.as_ref()),
            None => {
                let head = self.unread_heads.get(&EntityKey::Part(part.to_owned()));
                (
                    head.and_then(|h| h.kind.as_ref()),
                    head.and_then(|h| h.catalog.as_ref()),
                )
            }
        };
        let of_item = || {
            let reference = catalog?;
            let skipped = || {
                self.unread_heads
                    .get(&EntityKey::Catalog(reference.clone()))
                    .and_then(|h| h.kind.as_ref())
            };
            self.catalog
                .get(reference)
                .map(|item| &item.kind)
                .or_else(skipped)
        };
        (kind.or_else(of_item).map(Id::as_str), catalog)
    }

    /// 種別 `kind` か、その継承元の、読めなかったファイル。
    fn unread_kind(&self, kind: &str) -> Option<&Target> {
        let of = |id: &str| self.unread_id(&Target::KindDef { id: id.to_owned() });
        of(kind).or_else(|| {
            self.kind_chain(kind)
                .into_iter()
                .find_map(|k| of(k.extends.as_ref()?.as_str()))
        })
    }

    fn may_have_role(&self, part: &str, roles: &[Role]) -> bool {
        let Some(kind) = self.head_of(part).0 else {
            return true;
        };
        // 役割は近い種別のものが勝つので、読めない継承元より手前に書かれていれば決まっている
        match self.kind_role(kind) {
            Some(role) => roles.contains(&role),
            None => self.unread_kind(kind).is_some(),
        }
    }
}

/// ファイル `file` が、対象 `target` を書くか。
fn writes(file: &Target, target: &Target) -> bool {
    match (file, target) {
        (Target::Param(ParamPath::Setting(file)), Target::Param(ParamPath::Setting(path))) => {
            holds(file, path)
        }
        (Target::Part { id }, _) => target.part() == Some(id),
        (Target::Mode { id: a, .. }, Target::Mode { id: b, .. })
        | (Target::Case { id: a, .. }, Target::Case { id: b, .. })
        | (Target::Maneuver { id: a, .. }, Target::Maneuver { id: b, .. })
        | (Target::Phase { id: a, .. }, Target::Phase { id: b, .. })
        | (Target::Configuration { id: a, .. }, Target::Configuration { id: b, .. })
        | (Target::Requirement { id: a, .. }, Target::Requirement { id: b, .. })
        | (Target::Catalog { id: a, .. }, Target::Catalog { id: b, .. }) => a == b,
        _ => file == target,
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

    fn part_file(id: &str) -> Target {
        Target::Part { id: id.to_owned() }
    }

    /// 役割の分かる種別 `battery`・`radio` と、`files` を飛ばした設計。
    fn skipped(files: &[Target]) -> Design {
        let kind = |role| KindDef {
            id: Id::default(),
            label: String::new(),
            label_en: None,
            description: None,
            extends: None,
            role: Some(role),
            states: Vec::new(),
            required: Vec::new(),
            optional: Vec::new(),
            ports: Default::default(),
        };
        Design {
            kinds: [
                (Id::from("battery"), kind(Role::Battery)),
                (Id::from("radio"), kind(Role::Transceiver)),
            ]
            .into(),
            load_diagnostics: files
                .iter()
                .map(|f| Diagnostic::error(TOML_SCHEMA, "test").with_target(f.clone()))
                .collect(),
            ..Design::default()
        }
    }

    fn head(kind: &str) -> UnreadHead {
        UnreadHead {
            kind: Some(Id::from(kind)),
            catalog: None,
        }
    }

    /// 拾えた種別で、読むはずだった計算を絞る。種別が分からない部品は、どの役割でもありうる。
    #[test]
    fn a_skipped_part_counts_only_for_the_roles_it_may_have() {
        let mut d = skipped(&[part_file("BAT"), part_file("UNKNOWN")]);
        d.unread_heads
            .insert(EntityKey::Part("BAT".to_owned()), head("battery"));
        assert_eq!(d.unread_parts(None).len(), 2);
        assert_eq!(d.unread_parts(Some(&[Role::Battery])).len(), 2);
        assert_eq!(
            d.unread_parts(Some(&[Role::Transceiver])),
            [&part_file("UNKNOWN")]
        );
    }

    /// 読めない継承元があっても、それより手前の種別に書かれた役割は決まっている。書かれていなければ、どの役割でもありうる。
    #[test]
    fn a_role_written_before_the_unread_base_kind_is_known() {
        let base = Target::KindDef { id: "base".into() };
        let mut d = skipped(std::slice::from_ref(&base));
        for (part, kind) in [("BAT", "battery"), ("STX", "radio")] {
            let mut p = crate::design::Part::new(part);
            p.kind = Some(Id::from(kind));
            d.parts.insert(Id::from(part), p);
            d.kinds.get_mut(kind).unwrap().extends = Some(Id::from("base"));
        }
        assert_eq!(d.unread_parts(Some(&[Role::Battery])), [&base]);
        assert!(d.unread_parts(Some(&[Role::ReactionWheel])).is_empty());
        d.kinds.get_mut("radio").unwrap().role = None;
        assert_eq!(d.unread_parts(Some(&[Role::ReactionWheel])), [&base]);
    }

    /// 同じ ID の部品を別のファイルから読めていれば、読めなかったことにしない。
    #[test]
    fn a_part_read_from_another_file_is_not_unread() {
        let mut d = skipped(&[part_file("BAT")]);
        assert!(d.unread_file(&part_file("BAT")).is_some());
        d.parts
            .insert(Id::from("BAT"), crate::design::Part::new("BAT"));
        assert!(d.unread_file(&part_file("BAT")).is_none());
        assert!(d.unread_parts(None).is_empty());
    }

    /// 拾えた確かめる先で、基準を失った判定を絞る。分からない要求は、どの判定の基準でもありうる。
    #[test]
    fn a_skipped_requirement_counts_only_for_the_criteria_it_may_set() {
        let verify = Verification {
            analysis: Some("comm.link_budget".into()),
            check: Some("margin".into()),
            budget: None,
        };
        let known = UnreadRequirement {
            verify: UnreadVerification::known(verify),
            input: Kept::Known(None),
            ..Default::default()
        };
        let mut d = Design::default();
        d.unread_requirements.insert("R_LINK".to_owned(), known);
        let link = [Target::requirement("R_LINK", None)];
        assert_eq!(d.unread_criteria("comm.link_budget", "margin:s@GS"), link);
        assert!(d.unread_criteria("comm.link_budget", "pfd:s@GS").is_empty());
        assert!(d.unread_budget_limits(BudgetKind::Mass).is_empty());
        assert!(
            d.unread_inputs(RequirementInput::MissionDuration)
                .is_empty()
        );

        d.unread_requirements
            .insert("R_ANY".to_owned(), UnreadRequirement::default());
        assert_eq!(
            d.unread_criteria("comm.link_budget", "margin:s@GS").len(),
            2
        );
        let any = [Target::requirement("R_ANY", None)];
        assert_eq!(d.unread_budget_limits(BudgetKind::Mass), any);
        // 宣言の無い判定は基準を要求から取らないので、要求が読めなくても変わらない
        assert!(d.unread_criteria("comm.link_budget", "other").is_empty());

        assert_eq!(d.unread_inputs(RequirementInput::MissionDuration), any);
    }

    /// 要求 1 件を判定するときは、同じ解析の基準と同じバジェットの上限だけを外す。別の解析が入力として読む基準は残す。
    #[test]
    fn judging_a_requirement_keeps_the_unread_criteria_of_other_analyses() {
        let mut d = Design::default();
        d.unread_requirements
            .insert("R_ANY".to_owned(), UnreadRequirement::default());
        let margin = |d: &Design| d.unread_criteria("comm.link_budget", "margin:s@GS").len();
        let mass = |d: &Design| d.unread_budget_limits(BudgetKind::Mass).len();
        let of = |analysis: &str, check: Option<&str>| Verification {
            analysis: Some(analysis.into()),
            check: check.map(Into::into),
            budget: None,
        };
        let link = d.judging(&of("comm.link_budget", Some("pfd")));
        assert_eq!((margin(&link), mass(&link)), (0, 1));
        let throughput = d.judging(&of("comm.data_throughput", Some("backlog")));
        assert_eq!(margin(&throughput), 1);
        // 判定全体を確かめる要求は、その解析のどの基準にも左右される
        let whole = d.judging(&of("comm.link_budget", None));
        assert_eq!(margin(&whole), 1);
        let budget = d.judging(&Verification {
            budget: Some(BudgetKind::Mass),
            ..Default::default()
        });
        assert_eq!((margin(&budget), mass(&budget)), (1, 0));
        assert_eq!(budget.unread_budget_limits(BudgetKind::Power).len(), 1);
    }

    /// ケースやモードは、中の属性を指す対象でも、それを書くファイルに当たる。別の ID には当たらない。
    #[test]
    fn a_file_writes_every_attribute_of_its_entity() {
        let d = skipped(&[Target::case("hot", None)]);
        assert!(d.unread_file(&Target::case("hot", Some("mode"))).is_some());
        assert!(d.unread_file(&Target::case("cold", None)).is_none());
    }
}
