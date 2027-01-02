//! プロジェクトのルート（fune.toml）の探索と初期化（`fune init`）、git のブランチ名。

use crate::error::StoreError;
use crate::layout::{ALLOCATION_FILE, POLICY_FILE, PROJECT_FILE, WORK_DIR, mode_file};
use crate::write::entities::new_mode_text;
use crate::write::project::{new_allocation_text, new_policy_text, new_project_text};
use crate::write::{FileChange, commit};
use fune_model::design::{
    Allocation, Allocations, BudgetPolicy, CatalogSource, HarnessAllowance, MaturityFactors, Mode,
    Project, ProjectMeta,
};
use fune_model::id::Id;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// `start` から上へ fune.toml を探し、見つかったディレクトリを返す。
pub fn find_root(start: &Path) -> Result<PathBuf, StoreError> {
    let start = if start.is_absolute() {
        start.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| StoreError::io(start, e))?
            .join(start)
    };
    let start = resolve_dots(start);
    let mut dir = Some(start.as_path());
    while let Some(d) = dir {
        if d.join(PROJECT_FILE).is_file() {
            return Ok(d.to_path_buf());
        }
        dir = d.parent();
    }
    Err(StoreError::NotAProject {
        start: start.display().to_string(),
    })
}

/// `..` を含む開始パスを、OS が指す場所へ直す（字句上の `parent()` は `a/../b` の親を `a/..` → `a` と数えてしまう）。
/// 実在すれば `canonicalize`、なければ前から畳む（`..` の直前までの実在する接頭辞は、シンボリックリンクを解いてから親へ戻る。
/// 末尾が無くても `link/../x` は OS と同じく、リンク先の親の `x`）。`..` が無ければそのまま返す（シンボリックリンクも解かない）。
fn resolve_dots(path: PathBuf) -> PathBuf {
    if !path.components().any(|c| c == Component::ParentDir) {
        return path;
    }
    if let Ok(real) = path.canonicalize() {
        return real;
    }
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                // 実在する接頭辞は、リンクを解いてから親へ戻る（字句上の `pop` はリンク自身の親へ戻ってしまう）
                if let Ok(real) = out.canonicalize() {
                    out = real;
                }
                if !out.pop() {
                    out.push(c);
                }
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// git のブランチ名（`root` から上の `.git/HEAD` を読む。git でなければ None）。
/// 切り離された HEAD は commit の先頭 12 文字。worktree（`.git` がファイルで `gitdir: …`）にも対応する。
pub fn git_branch(root: &Path) -> Option<String> {
    let dot_git = root
        .ancestors()
        .map(|d| d.join(".git"))
        .find(|g| g.exists())?;
    let git_dir = if dot_git.is_file() {
        let text = std::fs::read_to_string(&dot_git).ok()?;
        let target = text.trim().strip_prefix("gitdir:")?.trim().to_string();
        let target = PathBuf::from(target);
        if target.is_absolute() {
            target
        } else {
            dot_git.parent()?.join(target)
        }
    } else {
        dot_git
    };
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    Some(head.strip_prefix("ref: refs/heads/").map_or_else(
        || head.get(..12).unwrap_or(head).to_string(),
        str::to_string,
    ))
}

/// 新しいプロジェクトの雛形の中身（設定・配分・方針・モード）。本文は store の書き出し関数（`write::project`・
/// `write::entities::new_mode_text`）が作る。
fn template_design(name: &str) -> (Project, Allocations, BudgetPolicy, Mode) {
    let project = Project {
        meta: ProjectMeta {
            name: name.replace('"', ""),
            ..ProjectMeta::default()
        },
        modes: None,
        catalogs: vec![CatalogSource {
            name: "local".to_owned(),
            path: Some("catalog".to_owned()),
            git: None,
            rev: None,
        }],
    };
    let allocations = Allocations {
        mass: Some(Allocation {
            limit: None,
            system_margin: 0.1,
            alloc: BTreeMap::new(),
        }),
        power: None,
        data: None,
    };
    let factors = |off_the_shelf, modified, new| MaturityFactors {
        off_the_shelf: Some(off_the_shelf),
        modified: Some(modified),
        new: Some(new),
    };
    let policy = BudgetPolicy {
        growth: factors(0.05, 0.1, 0.2),
        uncertainty: factors(0.03, 0.1, 0.2),
        harness: HarnessAllowance { allowance: 0.05 },
    };
    let safe = Mode {
        id: Id::new("SAFE"),
        label: None,
        description: Some("Run only the minimum equipment".to_owned()),
        states: BTreeMap::new(),

        max_duration: None,
        when: None,
        start: None,
        eclipse: Default::default(),
        joint: Default::default(),
    };
    (project, allocations, policy, safe)
}

/// 新しいプロジェクトの雛形（相対パス, 本文）。
pub fn template(name: &str) -> Result<Vec<(String, String)>, StoreError> {
    let (project, allocations, policy, safe) = template_design(name);
    Ok(vec![
        (PROJECT_FILE.to_owned(), new_project_text(&project)?),
        (
            ALLOCATION_FILE.to_owned(),
            new_allocation_text(&allocations),
        ),
        (POLICY_FILE.to_owned(), new_policy_text(&policy)?),
        (mode_file(safe.id.as_str()), new_mode_text(&safe)),
    ])
}

/// `dir` に新しいプロジェクトを作る（fune.toml が既にあれば誤り）。作ったファイルを返す。
pub fn init(dir: &Path, name: &str) -> Result<Vec<String>, StoreError> {
    if dir.join(PROJECT_FILE).exists() {
        return Err(StoreError::AlreadyExists {
            path: dir.join(PROJECT_FILE).display().to_string(),
        });
    }
    let mut files = template(name)?;
    files.push((".gitignore".to_string(), format!("{WORK_DIR}/\n")));
    let changes: Vec<FileChange> = files
        .iter()
        .filter(|(path, _)| !dir.join(path).exists())
        .map(|(path, text)| FileChange {
            path: path.clone(),
            before: None,
            after: Some(text.clone()),
        })
        .collect();
    commit(dir, &changes)?;
    Ok(changes.into_iter().map(|c| c.path).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 末尾が無くても、`link/../missing` はリンク先の親の `missing`（別のプロジェクト）から探す（#727）。
    #[cfg(unix)]
    #[test]
    fn a_missing_tail_after_a_symlink_resolves_through_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let (base, other) = (dir.path().join("base"), dir.path().join("other"));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(other.join("child")).unwrap();
        std::fs::write(base.join(PROJECT_FILE), "").unwrap();
        std::fs::write(other.join(PROJECT_FILE), "").unwrap();
        std::os::unix::fs::symlink(other.join("child"), base.join("link")).unwrap();
        let root = find_root(&base.join("link/../missing")).unwrap();
        assert_eq!(root, other.canonicalize().unwrap());
        // 普通の `A/sub/..` と、存在しない末尾の字句処理は変わらない
        assert_eq!(find_root(&base.join("x/..")).unwrap(), base);
    }

    #[test]
    fn reads_the_git_branch() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(git_branch(dir.path()), None);
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::create_dir_all(dir.path().join("sat")).unwrap();
        assert_eq!(git_branch(&dir.path().join("sat")).as_deref(), Some("main"));
        std::fs::write(dir.path().join(".git/HEAD"), "0123456789abcdef0123\n").unwrap();
        assert_eq!(git_branch(dir.path()).as_deref(), Some("0123456789ab"));
        let wt = tempfile::tempdir().unwrap();
        std::fs::write(
            wt.path().join(".git"),
            format!("gitdir: {}\n", dir.path().join(".git").display()),
        )
        .unwrap();
        assert_eq!(git_branch(wt.path()).as_deref(), Some("0123456789ab"));
    }

    /// 雛形は任意の質量上限やモードの表示名を持たず、正規形で書き出す。
    #[test]
    fn template_text_is_unchanged() {
        let files: std::collections::BTreeMap<String, String> =
            template("sample").unwrap().into_iter().collect();
        let expected = [
            (
                "fune.toml",
                "[project]\nname   = \"sample\"\nschema = 2\ntoml   = \"1.0\"\n\n[[catalog]]\nname = \"local\"\npath = \"catalog\"\n",
            ),
            (
                "budget/allocation.toml",
                "[mass]\nsystem_margin = 0.1\n\n[mass.alloc]\n",
            ),
            (
                "budget/policy.toml",
                "[growth]\noff_the_shelf = 0.05\nmodified      = 0.1\nnew           = 0.2\n\n[uncertainty]\noff_the_shelf = 0.03\nmodified      = 0.1\nnew           = 0.2\n\n[harness]\nallowance = 0.05\n",
            ),
            (
                "modes/SAFE.toml",
                "description = \"Run only the minimum equipment\"\n\n[states]\n",
            ),
        ];
        assert_eq!(files.len(), expected.len(), "{:?}", files.keys());
        for (path, text) in expected {
            assert_eq!(files.get(path).map(String::as_str), Some(text), "{path}");
        }
        // 名前の `"` は落とす（引用の中に書けないため）
        let quoted: std::collections::BTreeMap<String, String> =
            template("a\"b").unwrap().into_iter().collect();
        assert!(quoted["fune.toml"].contains("name   = \"ab\""));
        // 雛形は正規形（`fune fmt` で変わらない）
        for (path, text) in &files {
            assert_eq!(
                &crate::format::format_text(path, text).unwrap(),
                text,
                "{path}"
            );
        }
    }

    #[test]
    fn init_then_find_root_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let created = init(dir.path(), "demo").unwrap();
        assert!(created.contains(&"fune.toml".to_string()));
        std::fs::create_dir_all(dir.path().join("parts/aocs")).unwrap();
        let root = find_root(&dir.path().join("parts/aocs")).unwrap();
        assert_eq!(root, dir.path());
        let snap = crate::read::load(&root).unwrap();
        assert_eq!(snap.design.project.meta.name, "demo");
        assert!(
            snap.design.load_diagnostics.is_empty(),
            "{:?}",
            snap.design.load_diagnostics
        );
        assert!(init(dir.path(), "again").is_err());
    }

    /// まだ無いディレクトリにも作れる（親ディレクトリも作る。書き込み先の包含検査は作ったあとのルートで行う）。
    #[test]
    fn init_creates_a_missing_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("new/project");
        let created = init(&root, "demo").unwrap();
        assert!(created.contains(&"fune.toml".to_string()));
        assert!(root.join("fune.toml").is_file());
    }

    /// `..` を含む開始パスは、OS が指す場所から探す（祖先でないプロジェクトを選ばない）（#696）。
    #[test]
    fn find_root_resolves_parent_components() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(base.join("A")).unwrap();
        std::fs::create_dir_all(base.join("B")).unwrap();
        std::fs::write(base.join("A/fune.toml"), "").unwrap();
        // B はプロジェクトでなく、祖先にも無い。A から ../B で指しても A を返さない
        let err = find_root(&base.join("A/../B")).unwrap_err();
        assert!(matches!(err, StoreError::NotAProject { .. }), "{err:?}");
        // 実在しない場所も字句上で畳んで探す
        assert!(find_root(&base.join("A/../B/none")).is_err());
        assert_eq!(find_root(&base.join("B/../A")).unwrap(), base.join("A"));
        assert_eq!(find_root(&base.join("A/sub/..")).unwrap(), base.join("A"));
    }
}
