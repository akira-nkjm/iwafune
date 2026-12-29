//! 部品・モード・マヌーバ・フェーズの読み出し。**射影が部品やモードを並べる・ID で引くのはここを通す。**
//! 書かれているのに読み込みが飛ばしたファイル（`Design::unread_file`）があれば、並べるときも、そのファイルを読んだものとして記録する
//! （`malformed` が不足入力にするので、その部品やモードを除いた合計で計算を続けない）。

use super::Context;
use fune_model::Target;
use fune_model::builtin::Role;
use fune_model::design::{CatalogItem, LaunchInterface, Maneuver, Mode, Phase};
use fune_model::resolve::{Resolved, ResolvedPart};

impl<'a> Context<'a> {
    /// すべての部品（ID 順）。
    pub fn parts(&self) -> impl Iterator<Item = &'a ResolvedPart> + use<'a> {
        self.note_every_part();
        self.resolved.parts.values()
    }

    /// すべての部品を読んだものとして記録する（読めなかった部品があれば、それを除いた計算をしない）。
    pub(crate) fn note_every_part(&self) {
        self.note_files(self.design.unread_parts(None));
    }

    /// 役割（kind の role）が `roles` のどれかの部品と、ID を `named` で指した部品（ID 順）。読めなかった部品は、種別からどの役割でもないと
    /// 分かるときだけ無視する。
    pub fn parts_with(&self, roles: &[Role], named: &[&str]) -> Vec<&'a ResolvedPart> {
        self.note_files(self.design.unread_parts(Some(roles)));
        for id in named {
            self.part(id);
        }
        let found = self.resolved.parts.values().filter(|p| {
            p.role.is_some_and(|r| roles.contains(&r)) || named.contains(&p.id.as_str())
        });
        found.collect()
    }

    /// 部品 `id`（無ければ `None`）。属性だけを読む計算は取付先を使わないので、取付先のファイルは [`Context::mounted`] で記録する。
    pub fn part(&self, id: &str) -> Option<&'a ResolvedPart> {
        self.note_files(self.design.unread_definition(id));
        self.resolved.parts.get(id)
    }

    /// 部品 `id` の取付をたどって読む（機体座標の姿勢・関節・取付の祖先）ときの解決済みの設計。取付先のどれかのファイルが読めなければ
    /// 位置が決まらないので、そのファイルを読んだものとして記録する。**射影が姿勢や取付の祖先を読むのはここを通す。**
    pub(crate) fn mounted(&self, id: &str) -> &'a Resolved {
        self.note_files(self.design.unread_mounts(id));
        self.resolved
    }

    /// 打ち上げ条件が選んでいる品（参照が定義されていなければ `None`）。
    pub(crate) fn launch_item(&self, which: LaunchInterface) -> Option<&'a CatalogItem> {
        let item = Target::Catalog {
            id: self.design.launch_selection(which)?.to_owned(),
            attr: None,
        };
        self.note_unread(|t| *t == item);
        self.design.launch_item(which)
    }

    /// 表示順のモード（読んだものとして各モードを記録する）。
    pub fn ordered_modes(&self) -> Vec<&'a Mode> {
        self.note_unread(|t| matches!(t, Target::Mode { .. }));
        let modes = self.design.ordered_modes();
        for m in &modes {
            self.note(Target::mode(m.id.as_str(), None));
        }
        modes
    }

    /// モード `id`（無ければ `None`）。
    pub fn mode(&self, id: &str) -> Option<&'a Mode> {
        self.note_unread(|t| *t == Target::mode(id, None));
        self.design.modes.get(id)
    }

    /// 実行の順のマヌーバ。
    pub fn ordered_maneuvers(&self) -> Vec<&'a Maneuver> {
        self.note_unread(|t| matches!(t, Target::Maneuver { .. }));
        self.design.ordered_maneuvers()
    }

    /// マヌーバ `id`（無ければ `None`）。
    pub(crate) fn maneuver(&self, id: &str) -> Option<&'a Maneuver> {
        self.note_unread(|t| *t == Target::maneuver(id, None));
        self.design.maneuvers.get(id)
    }

    /// 並びの順のフェーズ。
    pub fn ordered_phases(&self) -> Vec<&'a Phase> {
        self.note_unread(|t| matches!(t, Target::Phase { .. }));
        self.design.ordered_phases()
    }

    /// 読めなかったファイルのうち `of` に当たるものを、読んだものとして記録する。
    pub(super) fn note_unread(&self, of: impl Fn(&Target) -> bool) {
        self.note_files(
            self.design
                .unread_files()
                .map(|(file, _)| file)
                .filter(|t| of(t)),
        );
    }

    pub(super) fn note_files<'t>(&self, files: impl IntoIterator<Item = &'t Target>) {
        for file in files {
            self.note(file.clone());
        }
    }
}
