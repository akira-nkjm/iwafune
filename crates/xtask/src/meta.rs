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
/// 実体がワークスペースの中にあるファイル・ディレクトリは、実体（正規のパス）ごとに一度だけ扱い、別名を先に辿っても
/// 実体のパス（`root` 以下）で出す（検査は許可するパスで判定するので、別名の名前で判定させない）。
/// 実体が外にあるものは、中にある名前（別名）ごとに出す（パスで判定する検査が、範囲にある別名を見落とさないように）。
/// 中のディレクトリは、別名から先に辿っても実体のパスで辿り、実体が見ないディレクトリ（`SKIP`）の下なら辿らない。
/// 外のディレクトリは、辿っている途中の祖先と同じ実体なら辿らない（循環を避ける）。
pub fn source_files(root: &Path) -> Result<Vec<PathBuf>> {
    let canonical_root = std::fs::canonicalize(root)?;
    let mut out = Vec::new();
    // 辿るディレクトリと、その祖先の実体の列
    let mut stack = vec![(root.to_path_buf(), Vec::new())];
    let mut visited = BTreeSet::new();
    let mut listed = BTreeSet::new();
    while let Some((alias, mut ancestors)) = stack.pop() {
        let real = std::fs::canonicalize(&alias)?;
        // 中のディレクトリは実体のパスで辿り（中の名前を実体の側で出す）、見ないディレクトリの下なら別名から来ても辿らない
        let dir = match real.strip_prefix(&canonical_root) {
            Ok(inside) => {
                if inside
                    .components()
                    .any(|c| SKIP.contains(&c.as_os_str().to_string_lossy().as_ref()))
                    || !visited.insert(real.clone())
                {
                    continue;
                }
                // 外のディレクトリを経由して入った場合も、祖先の列は中の実体から数え直す（外の祖先を残すと、中の実体の下の
                // 外へのリンクを循環とみなして落とす。中の循環は `visited` が止める）
                ancestors.clear();
                root.join(inside)
            }
            Err(_) if ancestors.contains(&real) => continue,
            Err(_) => alias,
        };
        ancestors.push(real);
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
                    stack.push((path, ancestors.clone()));
                }
            } else if kind.is_file() {
                let real = std::fs::canonicalize(&path)?;
                let listed_as = match real.strip_prefix(&canonical_root) {
                    Ok(inside) => root.join(inside),
                    Err(_) => path,
                };
                if listed.insert(listed_as.clone()) {
                    out.push(listed_as);
                }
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

    /// 別名を先に辿っても、検査に渡すパスは実体のパス（許可するパスで判定させるため）。実体が外のリンクは別名のまま出す。
    #[cfg(unix)]
    #[test]
    fn an_alias_is_listed_by_its_real_path_whichever_is_walked_first() {
        let root = ScratchDirectory::new();
        let outside = ScratchDirectory::new();
        std::fs::create_dir_all(root.path().join("crates/lib")).unwrap();
        std::fs::write(root.path().join("crates/lib/ode.rs"), "").unwrap();
        std::fs::write(outside.path().join("ext.rs"), "").unwrap();
        // "alias.rs" は "crates" より前に並ぶ名前（走査の順に依らず実体で出ること）
        std::os::unix::fs::symlink(
            root.path().join("crates/lib/ode.rs"),
            root.path().join("alias.rs"),
        )
        .unwrap();
        std::os::unix::fs::symlink(outside.path().join("ext.rs"), root.path().join("ext.rs"))
            .unwrap();
        let mut files = source_files(root.path()).unwrap();
        files.sort();
        assert_eq!(
            files,
            [
                root.path().join("crates/lib/ode.rs"),
                root.path().join("ext.rs")
            ]
        );
    }

    /// 実体が外にあるファイル・ディレクトリを 2 つの名前で指すと、どちらの名前でも出す（パスで判定する検査が、
    /// 検査の範囲にある別名を見落とさない）。外のディレクトリの中の循環は辿らない。
    #[cfg(unix)]
    #[test]
    fn every_alias_of_an_outside_source_is_listed() {
        let root = ScratchDirectory::new();
        let outside = ScratchDirectory::new();
        let src = root.path().join("crates/app/service/src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(outside.path().join("ext.rs"), "").unwrap();
        std::os::unix::fs::symlink(outside.path().join("ext.rs"), root.path().join("shared.rs"))
            .unwrap();
        std::os::unix::fs::symlink(outside.path().join("ext.rs"), src.join("linked.rs")).unwrap();
        let shared_dir = ScratchDirectory::new();
        std::fs::write(shared_dir.path().join("m.rs"), "").unwrap();
        std::os::unix::fs::symlink(shared_dir.path(), shared_dir.path().join("back")).unwrap();
        std::os::unix::fs::symlink(shared_dir.path(), root.path().join("a_dir")).unwrap();
        std::os::unix::fs::symlink(shared_dir.path(), src.join("b_dir")).unwrap();
        let mut files = source_files(root.path()).unwrap();
        files.sort();
        assert_eq!(
            files,
            [
                root.path().join("a_dir/m.rs"),
                src.join("b_dir/m.rs"),
                src.join("linked.rs"),
                root.path().join("shared.rs"),
            ]
        );
    }

    /// 中のディレクトリを別名から先に辿っても、その中は実体のパスで辿る（外を指すリンクを、検査の範囲にある実体の側の
    /// 名前で出す）。走査の順に依らないように、別名の名前をいくつか試す。
    #[cfg(unix)]
    #[test]
    fn an_inside_directory_reached_by_an_alias_is_walked_by_its_real_path() {
        for alias in ["a_shared", "shared", "z_shared"] {
            let root = ScratchDirectory::new();
            let outside = ScratchDirectory::new();
            std::fs::write(outside.path().join("ext.rs"), "").unwrap();
            std::os::unix::fs::symlink(
                root.path().join("crates/app/service/src"),
                root.path().join(alias),
            )
            .unwrap();
            let src = root.path().join("crates/app/service/src");
            std::fs::create_dir_all(&src).unwrap();
            std::os::unix::fs::symlink(outside.path().join("ext.rs"), src.join("linked.rs"))
                .unwrap();
            assert_eq!(
                source_files(root.path()).unwrap(),
                [src.join("linked.rs")],
                "{alias}"
            );
        }
    }

    /// 外のディレクトリを経由して中のディレクトリへ戻った場合（`shared → X`、`X/back → Y`）、中に切り替えた後の祖先の列には
    /// 外の `X` を残さない。残すと、実体 `Y` の `Y/ext → X` が循環とみなされ、`Y` の下の外のファイルを落とす。
    #[cfg(unix)]
    #[test]
    fn walking_an_inside_directory_through_an_outside_one_keeps_its_own_links() {
        // 走査の順はファイルシステム次第なので、別名を多く置き（先に作る）、どれかが `crates` より先に辿られるようにする
        let root = ScratchDirectory::new();
        let outside = ScratchDirectory::new();
        for n in 0..32 {
            std::os::unix::fs::symlink(outside.path(), root.path().join(format!("shared{n}")))
                .unwrap();
        }
        let src = root.path().join("crates/app/service/src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(outside.path().join("file.rs"), "").unwrap();
        std::os::unix::fs::symlink(&src, outside.path().join("back")).unwrap();
        std::os::unix::fs::symlink(outside.path(), src.join("ext")).unwrap();
        let files = source_files(root.path()).unwrap();
        assert!(files.contains(&src.join("ext/file.rs")), "{files:?}");
    }

    /// 見ないディレクトリ（target など）は、別名のリンクから辿っても見ない。名前が違うだけの `targeting` は辿る。
    #[cfg(unix)]
    #[test]
    fn a_link_to_a_skipped_directory_is_skipped() {
        let root = ScratchDirectory::new();
        for dir in ["target", "targeting"] {
            std::fs::create_dir(root.path().join(dir)).unwrap();
            std::fs::write(root.path().join(dir).join("source.rs"), "").unwrap();
        }
        std::os::unix::fs::symlink(root.path().join("target"), root.path().join("cache")).unwrap();
        std::os::unix::fs::symlink(root.path().join("targeting"), root.path().join("t_link"))
            .unwrap();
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
        // 実体がワークスペースの中にあるものは、別名でなく実体のパスで、一度だけ出す
        assert_eq!(files, [real.join("a.rs")]);
        std::os::unix::fs::symlink(root.path().join("absent.rs"), root.path().join("broken.rs"))
            .unwrap();
        assert!(source_files(root.path()).is_err());
    }
}
