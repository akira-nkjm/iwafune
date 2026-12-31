//! 解析のフォルダ（`tools/<ID>/`）の中身の指紋。許可（`approval`）と結果の記憶（`cache`）は、この指紋に結びつく。
//!
//! 含めないもの: `.` で始まる名前と `__pycache__`、実行ファイルを動かす解析ではさらに `target`（ビルドの途中のもの）。
//! 動かす実行ファイルは、どこにあっても必ず含める。含めないものは、動かすときにも使わせない:
//! `__pycache__` は `PYTHONPYCACHEPREFIX`、`.python-version` は uv の `--no-config` で読ませない（`runner`）。
//! Python の解析で `target` を除かないのは、Python のコードから `import` できてしまうため。

use crate::error::{Result, ServiceError};
use fune_model::design::Tool;
use fune_store::layout::TOOLS_DIR;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// 動かすもの（フォルダからの相対パス）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Program {
    Python(String),
    Binary(String),
}

/// 中身を読み終えた解析のフォルダ。
#[derive(Debug, Clone)]
pub(super) struct Folder {
    /// 解析の ID（`tools.` を付けない）
    pub(super) tool: String,
    /// リンクを解いた絶対パス
    pub(super) dir: PathBuf,
    pub(super) program: Program,
    pub(super) contents: Contents,
}

/// フォルダの中身: 相対パス（`/` 区切り） → 中身の SHA-256。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Contents(pub(super) BTreeMap<String, String>);

impl Contents {
    /// 全体の指紋（名前と中身のどちらが変わっても変わる）。
    pub(super) fn fingerprint(&self) -> String {
        let mut hash = Sha256::new();
        for (name, content) in &self.0 {
            hash.update(name.len().to_le_bytes());
            hash.update(name);
            hash.update(content);
        }
        hex(&hash.finalize())
    }
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Folder {
    /// 設計 `root` の解析 `tool` のフォルダを読む。動かすファイルが無い・フォルダの外を指すリンクがあるなら誤り。
    pub(super) fn read(root: &Path, tool: &Tool) -> Result<Self> {
        let id = tool.id.as_str();
        let problem = |message: String| ServiceError::Analysis(format!("tools.{id}: {message}"));
        let program = match (&tool.script, &tool.bin) {
            (Some(script), None) => Program::Python(script.clone()),
            (None, Some(bin)) => Program::Binary(bin.clone()),
            _ => {
                let what = "tool.toml must say what to run: `script` or `bin`";
                return Err(problem(what.into()));
            }
        };
        let unreadable =
            |path: &Path, e: &io::Error| problem(format!("Cannot read {}: {e}", path.display()));
        let real_root = root.canonicalize().map_err(|e| unreadable(root, &e))?;
        let place = real_root.join(TOOLS_DIR).join(id);
        let dir = place.canonicalize().map_err(|e| unreadable(&place, &e))?;
        if dir != place {
            let real = dir.display();
            return Err(problem(format!(
                "its folder is a link to {real}; put the folder itself in the project"
            )));
        }
        let mut walk = Walk {
            dir: &dir,
            skip_target: matches!(program, Program::Binary(_)),
            contents: Contents::default(),
        };
        walk.directory(&dir).map_err(problem)?;
        walk.program(&program).map_err(problem)?;
        let contents = walk.contents;
        Ok(Self {
            tool: id.to_owned(),
            dir,
            program,
            contents,
        })
    }
}

struct Walk<'a> {
    dir: &'a Path,
    skip_target: bool,
    contents: Contents,
}

impl Walk<'_> {
    fn is_skipped(&self, name: &str) -> bool {
        name.starts_with('.') || name == "__pycache__" || (self.skip_target && name == "target")
    }

    fn directory(&mut self, at: &Path) -> Result<(), String> {
        let unreadable = |e: io::Error| format!("Cannot read {}: {e}", at.display());
        for entry in std::fs::read_dir(at).map_err(unreadable)? {
            let entry = entry.map_err(unreadable)?;
            let path = entry.path();
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Err(format!("The name of {} is not UTF-8", path.display()));
            };
            if self.is_skipped(name) {
                continue;
            }
            let kind = entry.file_type().map_err(unreadable)?;
            if kind.is_dir() {
                self.directory(&path)?;
            } else {
                self.file(&path, kind.is_symlink())?;
            }
        }
        Ok(())
    }

    /// ファイル 1 つ（リンクなら指す先の中身）を加える。
    fn file(&mut self, path: &Path, is_link: bool) -> Result<(), String> {
        let name = relative(self.dir, path)?;
        if is_link {
            let real = path
                .canonicalize()
                .map_err(|e| format!("Cannot follow the link `{name}`: {e}"))?;
            if !real.starts_with(self.dir) {
                return Err(format!(
                    "`{name}` is a link to {}, outside the folder; copy the file into the folder",
                    real.display()
                ));
            }
            if real.is_dir() {
                return Err(format!(
                    "`{name}` is a link to a directory; use the directory itself"
                ));
            }
        }
        let content = digest(path).map_err(|e| format!("Cannot read `{name}`: {e}"))?;
        self.contents.0.insert(name, content);
        Ok(())
    }

    /// 動かすファイル（とロックファイル）があることを確かめる。実行ファイルは、除いた場所にあっても加える。
    fn program(&mut self, program: &Program) -> Result<(), String> {
        match program {
            Program::Python(script) => {
                if !self.contents.0.contains_key(script) {
                    return Err(format!("the file `{script}` does not exist"));
                }
                let lock = lock_file(script);
                if self.contents.0.contains_key(&lock) {
                    return Ok(());
                }
                Err(format!(
                    "the lock file `{lock}` does not exist; create it with `uv lock --script {script}` in {}",
                    self.dir.display()
                ))
            }
            Program::Binary(bin) => {
                let path = self.dir.join(bin);
                if !path.is_file() {
                    return Err(format!(
                        "the executable `{bin}` does not exist; build it first"
                    ));
                }
                self.file(&path, true)
            }
        }
    }
}

/// `uv lock --script` が作るロックファイルの名前。
pub(super) fn lock_file(script: &str) -> String {
    format!("{script}.lock")
}

fn relative(dir: &Path, path: &Path) -> Result<String, String> {
    path.strip_prefix(dir)
        .ok()
        .and_then(Path::to_str)
        .map(|name| name.replace(std::path::MAIN_SEPARATOR, "/"))
        .ok_or_else(|| format!("The name of {} cannot be used", path.display()))
}

/// ファイルの中身の SHA-256（ふつうのファイルだけ。名前付きパイプは読むと止まるので断る）。
fn digest(path: &Path) -> io::Result<String> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::other("it is not a regular file"));
    }
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut chunk = vec![0; 64 * 1024];
    loop {
        match file.read(&mut chunk) {
            Ok(0) => return Ok(hex(&hash.finalize())),
            Ok(n) => hash.update(&chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(all(test, unix))]
mod tests;
