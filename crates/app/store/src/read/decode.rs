//! ファイル群 → Design（構文と形の誤りは `load_diagnostics` に残して、そのファイルを読み飛ばす）。
//!
//! 形の解釈は serde の derive（model の型）と、属性の値だけは [`crate::codec`] が持つ。

use super::files::FileSet;
use super::{profile, spans};
use crate::layout::{self, FileRole};
use fune_model::design::unread::{
    Kept, TOML_SCHEMA, TOML_SYNTAX, UnreadRequirement, UnreadVerification,
};
use fune_model::design::{AnalysisSystem, Design, Project};
use fune_model::id::Id;
use fune_model::{Diagnostic, Severity, Target};
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;

pub(super) struct Decoder<'f> {
    pub(super) design: Design,
    pub(super) files: &'f FileSet,
    /// 共有カタログのキャッシュのファイル（ルートからの相対パス。読み取り専用）
    pub(super) shared: FileSet,
    /// 部品 ID → `parts/` からのディレクトリの列
    pub(super) part_dirs: BTreeMap<String, Vec<String>>,
}

/// ファイル群を Design にする（revision は呼び出し側が入れる）。
pub fn decode(files: &FileSet) -> Design {
    let mut d = Decoder {
        design: Design::default(),
        files,
        shared: FileSet::new(),
        part_dirs: BTreeMap::new(),
    };
    d.collect_shared();
    d.index_spans();
    d.read_project();
    d.read_lock();
    let catalogs: Vec<(String, String)> = d
        .design
        .project
        .catalogs
        .iter()
        .filter_map(|c| {
            c.path
                .clone()
                .map(|p| (c.name.clone(), p.trim_end_matches('/').to_string()))
        })
        .collect();
    let mut roles: Vec<(FileRole, &str)> = files
        .paths()
        .filter(|p| p.ends_with(".toml"))
        .map(|p| (layout::classify(p, &catalogs), p))
        .collect();
    // 属性定義を先に読む（値の型で文字列の読み方が決まる）。
    roles.sort_by_key(|(role, _)| match role {
        FileRole::Project => 0,
        FileRole::Attribute(_) | FileRole::Kind(_) => 1,
        _ => 2,
    });
    // 読み込みの診断には、ファイルが書いているものを対象として付ける（`parts/` のファイルならその部品）。
    let mut targets: BTreeMap<String, Target> = roles
        .iter()
        .filter_map(|(role, path)| Some(((*path).to_owned(), layout::file_target(role)?)))
        .collect();
    // どのファイルも読めなかったエンティティの位置（最初のファイル）。後で、位置が無いものにだけ登録する。
    let mut unread: Vec<(fune_model::design::EntityKey, &str)> = Vec::new();
    for (role, path) in roles {
        let Some(entity) = layout::entity_key(&role) else {
            d.read_file(&role, path);
            continue;
        };
        // 同じ ID が複数のファイルにあるのは、ディレクトリの下に置ける品・出典・部品。位置は、読めた最初のファイルにする
        // （読めなかったファイルを位置にすると、表示している内容と別のファイルを編集してしまう）。
        // ほかの役割は 1 ID が 1 ファイルなので、読む前に登録する。
        let placed = d.design.source_map.file_of(&entity).is_some();
        let was_read = d.is_read(&role);
        if was_read.is_none() && !placed {
            d.design.source_map.insert_file(entity.clone(), path);
        }
        d.read_file(&role, path);
        if was_read == Some(false) && !placed {
            if d.is_read(&role) == Some(true) {
                d.design.source_map.insert_file(entity, path);
            } else {
                unread.push((entity, path));
            }
        }
    }
    for (entity, path) in unread {
        if d.design.source_map.file_of(&entity).is_none() {
            d.design.source_map.insert_file(entity, path);
        }
    }
    d.report_undeclared_tables();
    targets.extend(d.read_shared());
    d.build_tree();
    for diag in &mut d.design.load_diagnostics {
        if diag.target.is_none() {
            diag.target = diag.file.as_deref().and_then(|f| targets.get(f)).cloned();
        }
    }
    d.design
}

impl Decoder<'_> {
    pub(super) fn diag(
        &mut self,
        severity: Severity,
        code: &str,
        file: &str,
        line: Option<u32>,
        message: String,
    ) {
        let mut diag = Diagnostic::new(severity, code, message);
        diag.file = Some(file.to_string());
        diag.line = line;
        self.design.load_diagnostics.push(diag);
    }

    /// ディレクトリの下に置けるエンティティ（カタログ品・出典・部品）が、もう読めているか。ほかの役割は None。
    fn is_read(&self, role: &FileRole) -> Option<bool> {
        match role {
            FileRole::Catalog { source, id, .. } => Some(
                self.design
                    .catalog
                    .contains_key(&fune_model::design::CatalogRef::new(source, id)),
            ),
            FileRole::Source { id, .. } => Some(self.design.sources.contains_key(id.as_str())),
            FileRole::Part { id, .. } => Some(self.design.parts.contains_key(id.as_str())),
            _ => None,
        }
    }

    /// 本文（追跡ファイルか、共有カタログのキャッシュのファイル）。
    pub(super) fn text(&self, path: &str) -> Option<&str> {
        self.files.get(path).or_else(|| self.shared.get(path))
    }

    /// すべての TOML の構文を確かめ、キーの位置を索引にする。書き方の検出（§10.2）は追跡ファイルだけ
    /// （共有カタログのファイルはそのリポジトリの `fune fmt` が整える）。
    fn index_spans(&mut self) {
        let files = self.files;
        let shared = std::mem::take(&mut self.shared);
        let tracked = files.iter().map(|f| (f, true));
        let cached = shared.iter().map(|f| (f, false));
        for ((path, text), own) in tracked
            .chain(cached)
            .filter(|((p, _), _)| p.ends_with(".toml"))
        {
            match toml_edit::Document::parse(text.to_string()) {
                Ok(doc) => {
                    for (key, line, column) in spans::index(&doc) {
                        self.design.source_map.insert_key(path, key, line, column);
                    }
                    if !own {
                        continue;
                    }
                    for (severity, code, line, message) in profile::findings(path, &doc) {
                        self.diag(severity, code, path, (line > 0).then_some(line), message);
                    }
                }
                Err(e) => {
                    let line = e
                        .span()
                        .map(|s| spans::LineIndex::new(text).position(s.start).0);
                    self.diag(
                        Severity::Error,
                        TOML_SYNTAX,
                        path,
                        line,
                        e.message().to_string(),
                    );
                }
            }
        }
        self.shared = shared;
    }

    /// serde で読む。誤りは診断にして None。
    pub(super) fn parse<T: DeserializeOwned>(&mut self, path: &str) -> Option<T> {
        let text = self.text(path)?;
        if toml_edit::Document::parse(text.to_string()).is_err() {
            return None; // 構文の誤りは index_spans が報告済み
        }
        match toml::from_str::<T>(text) {
            Ok(v) => Some(v),
            Err(e) => {
                let line = e
                    .span()
                    .map(|s| spans::LineIndex::new(text).position(s.start).0);
                self.diag(
                    Severity::Error,
                    TOML_SCHEMA,
                    path,
                    line,
                    e.message().to_string(),
                );
                None
            }
        }
    }

    fn read_project(&mut self) {
        if !self.files.contains(layout::PROJECT_FILE) {
            self.diag(
                Severity::Error,
                "layout.no_project",
                layout::PROJECT_FILE,
                None,
                "fune.toml not found".into(),
            );
            return;
        }
        if let Some(p) = self.parse::<Project>(layout::PROJECT_FILE) {
            self.design.project = p;
        }
    }

    /// ファイルに `id` が書かれていれば、ファイル名の ID と同じか確かめる（ID はファイル名が正）。
    fn check_id_field(&mut self, path: &str, expected: &str) {
        let Some(table) = self.text(path).and_then(|t| t.parse::<toml::Table>().ok()) else {
            return;
        };
        let Some(written) = table.get("id") else {
            return;
        };
        if written.as_str() != Some(expected) {
            let line = self.design.source_map.locate_in_file(path, &["id"]).line;
            self.diag(
                Severity::Error,
                "id.mismatch",
                path,
                line,
                format!("`id = {written}` differs from the id in the file name, `{expected}` (the id comes from the file name; remove the `id` line)"),
            );
        }
    }

    /// serde で読んで Design に置く（誤りは診断にして読み飛ばす）。
    pub(super) fn read_into<T: DeserializeOwned>(
        &mut self,
        path: &str,
        put: impl FnOnce(&mut Design, T),
    ) {
        if let Some(v) = self.parse::<T>(path) {
            put(&mut self.design, v);
        }
    }

    fn read_file(&mut self, role: &FileRole, path: &str) {
        use fune_model::design as d;
        if let Some(expected) = file_id(role) {
            self.check_id_field(path, expected);
        }
        match role {
            FileRole::Project | FileRole::Reserved => {}
            FileRole::Allocation => self.read_into(path, |g, v| g.budget.allocation = v),
            FileRole::Policy => self.read_into(path, |g, v| g.budget.policy = v),
            FileRole::Attribute(id) => self.read_into(path, |g, mut v: d::AttributeDef| {
                v.id = Id::new(id);
                g.attributes.insert(Id::new(id), v);
            }),
            FileRole::Kind(id) => self.read_into(path, |g, mut v: d::KindDef| {
                v.id = Id::new(id);
                g.kinds.insert(Id::new(id), v);
            }),
            FileRole::Catalog { source, dirs, id } => {
                let _ = self.read_catalog(path, &fune_model::design::CatalogRef::new(source, id), dirs);
            }
            FileRole::Part { dirs, id } => self.read_part(path, dirs, id),
            FileRole::Mode(id) => self.read_into(path, |g, mut v: d::Mode| {
                v.id = Id::new(id);
                g.modes.insert(Id::new(id), v);
            }),
            FileRole::Net(id) => self.read_into(path, |g, mut v: d::Net| {
                v.id = Id::new(id);
                g.nets.insert(Id::new(id), v);
            }),
            FileRole::Harness(id) => self.read_into(path, |g, mut v: d::Harness| {
                v.id = Id::new(id);
                g.harnesses.insert(Id::new(id), v);
            }),
            FileRole::Case(id) => self.read_into(path, |g, mut v: d::Case| {
                v.id = Id::new(id);
                g.cases.insert(Id::new(id), v);
            }),
            FileRole::Source { dirs, id } => {
                let _ = self.read_source(path, id, dirs);
            }
            FileRole::Maneuver(id) => self.read_into(path, |g, mut v: d::Maneuver| {
                v.id = Id::new(id);
                g.maneuvers.insert(Id::new(id), v);
            }),
            FileRole::Phase(id) => self.read_into(path, |g, mut v: d::Phase| {
                v.id = Id::new(id);
                g.phases.insert(Id::new(id), v);
            }),
            FileRole::Configuration(id) => self.read_into(path, |g, mut v: d::Configuration| {
                v.id = Id::new(id);
                g.configurations.insert(Id::new(id), v);
            }),
            FileRole::Table(id) => self.read_table(path, id),
            FileRole::Tool(id) => self.read_into(path, |g, mut v: d::Tool| {
                v.id = Id::new(id);
                g.tools.insert(Id::new(id), v);
            }),
            FileRole::Requirement(id) => match self.parse::<d::Requirement>(path) {
                Some(mut v) => {
                    v.id = Id::new(id);
                    self.design.requirements.insert(Id::new(id), v);
                }
                None => {
                    let kept = self.kept_requirement(path);
                    self.design.unread_requirements.insert(id.clone(), kept);
                }
            },
            FileRole::Conditions(name) => self.read_conditions(path, name),
            FileRole::Ground(id) => self.read_into(path, |g, mut v: d::GroundStationSettings| {
                v.id = id.clone();
                g.conditions.ground.insert(id.clone(), v);
            }),
            FileRole::Analysis(system) => self.read_analysis(path, *system),
            FileRole::CommonAnalysis => self.design.analysis.common = self.parse(path),
            FileRole::View(id) => self.read_into(path, |g, mut v: d::ViewLayout| {
                v.id = id.clone();
                g.views.insert(id.clone(), v);
            }),
            FileRole::Other => self.diag(
                Severity::Warning,
                "layout.unknown_file",
                path,
                None,
                "This file matches none of the directory conventions (docs/model.md §11), so it is ignored".into(),
            ),
        }
    }

    /// 飛ばす要求のファイルから、確かめる先・入力・文だけを拾う（`Design::unread_requirements`）。
    fn kept_requirement(&self, path: &str) -> UnreadRequirement {
        let Some(table) = self.text(path).and_then(|t| t.parse::<toml::Table>().ok()) else {
            return UnreadRequirement::default();
        };
        let written = |key: &str| Some(table.get(key)?.as_str()?.to_owned());
        UnreadRequirement {
            label: written("label"),
            statement: written("statement"),
            statement_en: written("statement_en"),
            verify: kept_verify(&table),
            input: kept(&table, "input"),
            not_for: None,
        }
    }

    fn read_conditions(&mut self, path: &str, name: &str) {
        match name {
            "orbit" => self.design.conditions.orbit = self.parse(path),
            "launch" => self.design.conditions.launch = self.parse(path),
            _ => {}
        }
    }

    fn read_analysis(&mut self, path: &str, system: AnalysisSystem) {
        match system {
            AnalysisSystem::Power => self.design.analysis.power = self.parse(path),
            AnalysisSystem::Aocs => self.design.analysis.aocs = self.parse(path),
            AnalysisSystem::Cdh => self.design.analysis.cdh = self.parse(path),
            AnalysisSystem::Comm => self.design.analysis.comm = self.parse(path),
            AnalysisSystem::Thermal => self.design.analysis.thermal = self.parse(path),
            AnalysisSystem::Structure => self.design.analysis.structure = self.parse(path),
            AnalysisSystem::Payload => self.design.analysis.payload = self.parse(path),
            AnalysisSystem::Propulsion => self.design.analysis.propulsion = self.parse(path),
        }
    }
}

/// 1 ファイル 1 エンティティで、ID がファイル名で決まる役割の ID。
fn file_id(role: &FileRole) -> Option<&str> {
    match role {
        FileRole::Attribute(id)
        | FileRole::Kind(id)
        | FileRole::Mode(id)
        | FileRole::Net(id)
        | FileRole::Harness(id)
        | FileRole::Case(id)
        | FileRole::Source { id, .. }
        | FileRole::Maneuver(id)
        | FileRole::Phase(id)
        | FileRole::Configuration(id)
        | FileRole::Requirement(id)
        | FileRole::Table(id)
        | FileRole::Tool(id)
        | FileRole::Ground(id)
        | FileRole::View(id) => Some(id),
        _ => None,
    }
}

/// 飛ばした要求の `[verify]` を欄ごとに拾う。知らないキーは欄の名前の誤りかもしれないので、書かれていない欄は分からないとする。
/// ただし、確かめる先は解析かバジェットのどちらか 1 つなので、一方が書かれていれば他方は書かれていない。
fn kept_verify(table: &toml::Table) -> UnreadVerification {
    let Some(written) = table.get("verify") else {
        return UnreadVerification::known(Default::default());
    };
    let Some(verify) = written.as_table() else {
        return UnreadVerification::default();
    };
    let has = |key: &str| verify.contains_key(key);
    let unknown = |k: &String| !["analysis", "check", "budget"].contains(&k.as_str());
    let misnamed = verify.keys().any(unknown);
    let mut out = UnreadVerification {
        analysis: kept(verify, "analysis"),
        check: kept(verify, "check"),
        budget: kept(verify, "budget"),
    };
    if misnamed && !has("budget") {
        if !has("analysis") {
            out.analysis = Kept::Unclear;
        }
        if !has("check") {
            out.check = Kept::Unclear;
        }
        if !has("analysis") && !has("check") {
            out.budget = Kept::Unclear;
        }
    }
    out
}

/// 表 `table` の欄 `key`（書かれていなければ既定の値。書かれているのに読めなければ分からない）。
fn kept<T: DeserializeOwned + Default>(table: &toml::Table, key: &str) -> Kept<T> {
    match table.get(key) {
        None => Kept::Known(T::default()),
        Some(v) => v.clone().try_into().map_or(Kept::Unclear, Kept::Known),
    }
}
