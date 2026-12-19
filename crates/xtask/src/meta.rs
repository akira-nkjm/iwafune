//! `cargo metadata` の読み込みと、ソースのファイルの一覧（検査が共有する入力）。

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `cargo metadata` の必要な部分。
#[derive(Deserialize)]
pub struct Metadata {
    /// ワークスペースの crate。
    pub packages: Vec<Package>,
    /// ワークスペースのルート。
    pub workspace_root: PathBuf,
}

/// ワークスペースの crate 1 つ。
#[derive(Deserialize)]
pub struct Package {
    /// crate 名。
    pub name: String,
    /// 依存。
    pub dependencies: Vec<Dependency>,
}

/// crate の依存 1 つ。
#[derive(Deserialize)]
pub struct Dependency {
    /// 依存先の名前。
    pub name: String,
    /// `dev` / `build` / なし（通常）。
    pub kind: Option<String>,
}

/// `cargo metadata --no-deps` を読む。
pub fn load() -> Result<Metadata> {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .context("cannot run cargo metadata")?;
    if !out.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    serde_json::from_slice(&out.stdout).context("cannot parse the output of cargo metadata")
}

/// 見ないディレクトリ名。
const SKIP: &[&str] = &["target", "node_modules", ".git", "dist", ".fune", ".claude"];

/// target・node_modules・.git などを除いたファイルの一覧。
/// シンボリックリンクは、リンク先が通常ファイルならそのファイルとして、ディレクトリなら中を辿る
/// （ビルドはリンク先のソースを読むので、検査も同じものを読む）。リンク先が無いリンクは、見落としにせず失敗にする。
/// ディレクトリのリンクは、同じ実体を二度辿らない（循環を避ける）。
pub fn source_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut visited = BTreeSet::new();
    while let Some(dir) = stack.pop() {
        if !visited.insert(std::fs::canonicalize(&dir)?) {
            continue;
        }
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let mut kind = entry.file_type()?;
            if kind.is_symlink() {
                kind = std::fs::metadata(&path)
                    .with_context(|| format!("broken symbolic link: {}", path.display()))?
                    .file_type();
            }
            if kind.is_dir() {
                if !SKIP.contains(&name.as_ref()) {
                    stack.push(path);
                }
            } else if kind.is_file() {
                out.push(path);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct ScratchDirectory(PathBuf);

    impl ScratchDirectory {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let base = std::env::temp_dir();
            loop {
                let path = base.join(format!(
                    "xtask-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match std::fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("cannot create a test directory: {error}"),
                }
            }
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for ScratchDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn source_list_excludes_special_files() {
        let root = ScratchDirectory::new();
        let pipe = root.path().join("pipe.rs");
        let status = Command::new("mkfifo").arg(&pipe).status().unwrap();
        assert!(status.success());
        assert!(source_files(root.path()).unwrap().is_empty());
    }

    #[test]
    fn target_prefix_does_not_exclude_source_directories() {
        let root = ScratchDirectory::new();
        for dir in ["target", "targeting"] {
            std::fs::create_dir(root.path().join(dir)).unwrap();
            std::fs::write(root.path().join(dir).join("source.rs"), "").unwrap();
        }
        assert_eq!(
            source_files(root.path()).unwrap(),
            [root.path().join("targeting/source.rs")]
        );
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_links_to_sources_are_listed_and_broken_ones_fail() {
        let root = ScratchDirectory::new();
        let real = root.path().join("real");
        std::fs::create_dir(&real).unwrap();
        std::fs::write(real.join("a.rs"), "").unwrap();
        std::os::unix::fs::symlink(real.join("a.rs"), root.path().join("link.rs")).unwrap();
        std::os::unix::fs::symlink(&real, root.path().join("dir_link")).unwrap();
        std::os::unix::fs::symlink(root.path(), real.join("loop")).unwrap();
        let mut files = source_files(root.path()).unwrap();
        files.sort();
        assert!(files.contains(&root.path().join("link.rs")));
        // 同じ実体のディレクトリは一度だけ辿る（`real` でも `dir_link` でも、`a.rs` は 1 回）
        assert_eq!(files.iter().filter(|f| f.ends_with("a.rs")).count(), 1);
        std::os::unix::fs::symlink(root.path().join("absent.rs"), root.path().join("broken.rs"))
            .unwrap();
        assert!(source_files(root.path()).is_err());
    }
}
