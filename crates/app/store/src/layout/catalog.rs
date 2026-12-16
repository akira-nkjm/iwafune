//! カタログ品の置き場所（docs/model.md §7.8・§12）。品のファイルは `<カタログのパス>/<ディレクトリ…>/<ID>.toml`。
//! ディレクトリは置き場所だけで、品の ID（ファイル名）にも部品からの参照にも入らない。

use super::subdir::{dir_below, file_in_dir, parse_subdir, shared_sub_dir, split_below};
use super::{FileRole, IGNORED_DIRS, PROJECT_DIRS, RESERVED_DIRS, SHARED_ITEMS_DIR};
use fune_model::Design;
use fune_model::design::{CatalogRef, CatalogSource, EntityKey};

/// カタログ品の置き場所。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogLocation {
    /// このプロジェクトの中（`[[catalog]] path = …`）。書き換えられる。`file` は今の（読んだ）ファイル、
    /// 読んでいない品はカタログの直下の既定の位置。`base` はカタログのディレクトリ
    Local { file: String, base: String },
    /// 共有カタログ（`[[catalog]] git = …`）。読み取り専用
    Shared { source: String },
    /// `<カタログ名>/<ID>` の形でない、またはカタログ名が fune.toml に無い
    Unknown,
}

/// カタログ品の参照（`"local/rw_10mNms"`）→ 置き場所。
pub fn catalog_location(design: &Design, reference: &str) -> CatalogLocation {
    let Some((source, id)) = CatalogRef::split(reference) else {
        return CatalogLocation::Unknown;
    };
    match design.project.catalogs.iter().find(|c| c.name == source) {
        Some(c) => match c.local_dir() {
            // プロジェクトの外を指すパス（`..`・絶対パス）は編集先にしない
            Some(path) if !is_inside_project(path) => CatalogLocation::Unknown,
            Some(path) => {
                let base = path.trim_end_matches('/').to_string();
                let file = design
                    .source_map
                    .file_of(&EntityKey::Catalog(reference.into()))
                    .map_or_else(|| file_in_dir(&base, &[], id), str::to_string);
                CatalogLocation::Local { file, base }
            }
            None => CatalogLocation::Shared {
                source: source.to_string(),
            },
        },
        None => CatalogLocation::Unknown,
    }
}

/// `fune.toml` に書かれたカタログのパスが、プロジェクトの中の相対パスか（`..`・絶対パス・空は外）。
/// **書き換えるカタログの場所がプロジェクトの中かの判定はここだけ**（`fune.toml` は配布された設計のものでありうる）。
fn is_inside_project(path: &str) -> bool {
    let path = path.trim_end_matches('/');
    !path.is_empty()
        && !path.contains('\\')
        && std::path::Path::new(path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

/// 品のディレクトリ（カタログのディレクトリからの名前の列。直下なら空）。読んでいない品は空。
/// 共有カタログの品はキャッシュの `catalog/` からの列。
pub fn catalog_item_dir(design: &Design, reference: &str) -> Vec<String> {
    let prefix = || -> Option<String> {
        let (source, _) = CatalogRef::split(reference)?;
        let c: &CatalogSource = design.project.catalogs.iter().find(|c| c.name == source)?;
        match c.local_dir() {
            Some(path) => Some(path.trim_end_matches('/').to_string()),
            None => shared_sub_dir(design, source, SHARED_ITEMS_DIR),
        }
    };
    dir_below(
        design,
        &EntityKey::Catalog(reference.into()),
        prefix().as_deref(),
    )
}

/// `catalogs`（カタログ名, ディレクトリ）のうち、このファイル（拡張子を除いた相対パス）を含む最も深いものの役割。
pub(super) fn catalog_role(stem_path: &str, catalogs: &[(String, String)]) -> Option<FileRole> {
    let (name, dirs, id) = catalogs
        .iter()
        .filter_map(|(name, dir)| {
            let (dirs, id) = split_below(stem_path, dir)?;
            Some((dir.len(), name, dirs, id))
        })
        .max_by_key(|(len, ..)| *len)
        .map(|(_, name, dirs, id)| (name, dirs, id))?;
    Some(FileRole::Catalog {
        source: name.clone(),
        dirs,
        id,
    })
}

/// 人が打ったローカルカタログのディレクトリ（プロジェクトのルートからの相対。`a/b`）→ `[[catalog]] path` に書く形。
/// 名前はそれぞれ ID の規則に従い（[`parse_subdir`]）、ルート自身・規約が使うディレクトリ（[`PROJECT_DIRS`]。`parts`・`sources` など）・
/// ほかのカタログのディレクトリと同じか、その中・外であるものは使えない。**ローカルカタログの置き場所の規則はここだけ。**
pub fn parse_local_catalog_path(design: &Design, text: &str) -> Result<String, String> {
    let dirs = parse_subdir(text)?;
    let Some(first) = dirs.first() else {
        return Err(
            "The catalog directory cannot be the project root (give a directory such as `catalog`)"
                .into(),
        );
    };
    // 大文字小文字を区別しないボリュームでは `Parts` と `parts` が同じ場所なので、小文字にそろえて比べる
    let used = PROJECT_DIRS.iter().chain(RESERVED_DIRS).chain(IGNORED_DIRS);
    if used.into_iter().any(|d| d.eq_ignore_ascii_case(first)) {
        return Err(format!(
            "`{first}` is a directory the project layout uses, so it cannot hold a catalog"
        ));
    }
    let path = dirs.join("/");
    for other in design
        .project
        .catalogs
        .iter()
        .filter_map(CatalogSource::local_dir)
    {
        let other = other.trim_end_matches('/');
        let (path_key, other_key) = (path.to_lowercase(), other.to_lowercase());
        let nested = |a: &str, b: &str| a == b || a.starts_with(&format!("{b}/"));
        if nested(&path_key, &other_key) || nested(&other_key, &path_key) {
            return Err(format!(
                "The directory `{path}` overlaps the directory `{other}` of another catalog"
            ));
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design_with(catalogs: &[(&str, &str)]) -> Design {
        let mut design = Design::default();
        for (name, path) in catalogs {
            design.project.catalogs.push(CatalogSource {
                name: (*name).to_string(),
                path: Some((*path).to_string()),
                git: None,
                rev: None,
            });
        }
        design
    }

    /// 大文字小文字だけが違うパスも、重複・予約ディレクトリとして拒む（#696）。
    #[test]
    fn local_catalog_paths_are_compared_ignoring_case() {
        let design = design_with(&[("local", "catalog")]);
        for text in ["Catalog", "CATALOG/sub", "Parts", "Sources", "Modes"] {
            assert!(parse_local_catalog_path(&design, text).is_err(), "{text}");
        }
        assert_eq!(
            parse_local_catalog_path(&design, "lab").as_deref(),
            Ok("lab")
        );
    }

    /// プロジェクトの外を指すカタログのパスは、編集先にならない（#696）。
    #[test]
    fn catalog_paths_outside_the_project_are_not_edit_targets() {
        let design = design_with(&[
            ("up", "../outside"),
            ("deep", "a/../../outside"),
            ("abs", "/etc/catalog"),
            ("ok", "lab/items/"),
        ]);
        for name in ["up", "deep", "abs"] {
            assert_eq!(
                catalog_location(&design, &format!("{name}/x")),
                CatalogLocation::Unknown,
                "{name}"
            );
        }
        assert_eq!(
            catalog_location(&design, "ok/x"),
            CatalogLocation::Local {
                file: "lab/items/x.toml".into(),
                base: "lab/items".into()
            }
        );
    }
}
