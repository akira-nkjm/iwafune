//! 解析のフォルダ（`tools/<ID>/`）を作る: ひな形からか、あるコードを写して。許可はしない（作った後で、読んでから許可する）。
//! 既にあるフォルダには書かない（`fune_store::tool_folder`）。

mod templates;

use super::folder::lock_file;
use super::runner;
use super::{PYTHON_LIBRARY_FILE, TOOL_PREFIX};
use crate::error::{Result, ServiceError};
use crate::workspace::{Workspace, store_error};
use fune_model::id::{same_id, validate_entity_id};
use fune_store::StoreError;
use fune_store::layout::TOOLS_DIR;
use serde::Serialize;
use std::io;
use std::path::Path;

/// ひな形の言語。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Python,
    Rust,
}

/// 作った解析。
#[derive(Debug, Clone, Serialize)]
pub struct CreatedTool {
    /// `tools.<ID>`
    pub id: String,
    /// 設計のルートからの相対パス
    pub folder: String,
    /// 作ったファイル（フォルダからの相対パス）
    pub files: Vec<String>,
    /// 注意（ロックファイルを作れなかった理由など）
    pub notes: Vec<String>,
    /// 動かすまでにすること
    pub next: Vec<String>,
}

/// 作る途中の失敗（store の誤りか、このモジュールの誤り）。
struct Failed(ServiceError);

impl From<StoreError> for Failed {
    fn from(e: StoreError) -> Self {
        Self(store_error(e))
    }
}

fn written(path: &Path, result: io::Result<()>) -> std::result::Result<(), Failed> {
    result.map_err(|e| Failed(ServiceError::Store(format!("{}: {e}", path.display()))))
}

/// 動く例の入った、新しい解析を作る。
pub fn new_tool(ws: &Workspace, id: &str, language: Language) -> Result<CreatedTool> {
    let files = templates::files(id, language);
    let mut created = create(ws, id, |dir, _| {
        for (name, text) in &files {
            let path = dir.join(name);
            let parent = path.parent().unwrap_or(dir);
            written(
                &path,
                std::fs::create_dir_all(parent).and_then(|()| std::fs::write(&path, text)),
            )?;
        }
        Ok(match language {
            Language::Python => vec![format!("{id}.py")],
            Language::Rust => Vec::new(),
        })
    })?;
    if language == Language::Rust {
        created.next.push(format!(
            "cargo build --release --manifest-path {TOOLS_DIR}/{id}/Cargo.toml"
        ));
    }
    finish(&mut created, id);
    Ok(created)
}

/// あるコード 1 ファイルを写して、解析にする。`id` を省けば、拡張子を除いたファイルの名前。
pub fn add_tool(ws: &Workspace, file: &Path, id: Option<&str>) -> Result<CreatedTool> {
    let shown = file.display();
    let invalid = |message: String| ServiceError::InvalidInput(message);
    let text_of = |part: Option<&std::ffi::OsStr>| part.and_then(|p| p.to_str().map(str::to_owned));
    let (Some(name), Some(stem)) = (text_of(file.file_name()), text_of(file.file_stem())) else {
        return Err(invalid(format!("{shown} is not the name of a file")));
    };
    let meta = std::fs::metadata(file).map_err(|e| invalid(format!("Cannot read {shown}: {e}")))?;
    if !meta.is_file() {
        return Err(invalid(format!(
            "{shown} is not a file; add the file to run, then copy the files it needs into the new folder"
        )));
    }
    let python = Path::new(&name).extension().is_some_and(|e| e == "py");
    if !python && !is_executable(&meta) {
        return Err(invalid(format!(
            "{shown} is neither a Python script (.py) nor an executable; build the program first and add the result"
        )));
    }
    let id = match id {
        Some(id) => id,
        None if validate_entity_id(&stem).is_err() => {
            return Err(invalid(format!(
                "`{stem}` cannot be the name of an analysis; choose one with --id"
            )));
        }
        None => &stem,
    };
    let mut created = create(ws, id, |dir, notes| {
        copy(file, &dir.join(&name))?;
        let settings = dir.join("tool.toml");
        let text = templates::settings_of_existing(&name, python);
        written(&settings, std::fs::write(&settings, text))?;
        if !python {
            return Ok(Vec::new());
        }
        let lock = lock_file(&name);
        let existing = file.with_file_name(&lock);
        if existing.is_file() {
            copy(&existing, &dir.join(&lock))?;
            return Ok(Vec::new());
        }
        if !lists_packages(&dir.join(&name)) {
            notes.push(format!(
                "{name} does not say which packages it needs. Write them at its top (https://docs.astral.sh/uv/guides/scripts/), \
                 then run `uv lock --script {name}` in {TOOLS_DIR}/{id}"
            ));
            return Ok(Vec::new());
        }
        Ok(vec![name.clone()])
    })?;
    created.next.push(format!(
        "Write the inputs and outputs in {}/tool.toml",
        created.folder
    ));
    created.next.push(if python {
        format!("Take the inputs and return the outputs with {PYTHON_LIBRARY_FILE} (docs/tool-protocol.md)")
    } else {
        "Read the inputs and write the result in the form of docs/tool-protocol.md".to_owned()
    });
    finish(&mut created, id);
    Ok(created)
}

/// フォルダを作る。`fill` はファイルを書き、ロックファイルの要るスクリプトを返す。
fn create(
    ws: &Workspace,
    id: &str,
    fill: impl FnOnce(&Path, &mut Vec<String>) -> std::result::Result<Vec<String>, Failed>,
) -> Result<CreatedTool> {
    validate_entity_id(id).map_err(|e| ServiceError::InvalidInput(e.to_string()))?;
    let snapshot = ws.snapshot()?;
    if let Some(same) = snapshot
        .design
        .tools
        .keys()
        .find(|k| same_id(k.as_str(), id))
    {
        return Err(ServiceError::AlreadyExists {
            what: format!("{TOOLS_DIR}/{same}"),
        });
    }
    let mut notes = Vec::new();
    let mut files = Vec::new();
    fune_store::tool_folder::create(ws.root(), id, |dir| {
        for script in fill(dir, &mut notes)? {
            if let Err(e) = runner::lock(dir, &script) {
                notes.push(format!(
                    "The lock file was not created. Run `uv lock --script {script}` in {TOOLS_DIR}/{id}. Reason: {e}"
                ));
            }
        }
        written(dir, names(dir, "", &mut files))
    })
    .map_err(|Failed(e)| e)?;
    files.sort();
    Ok(CreatedTool {
        id: format!("{TOOL_PREFIX}{id}"),
        folder: format!("{TOOLS_DIR}/{id}"),
        files,
        notes,
        next: Vec::new(),
    })
}

fn finish(created: &mut CreatedTool, id: &str) {
    created.next.push(format!("fune tool approve {id}"));
    created.next.push(format!("fune analyze {}", created.id));
}

/// `dir` の下のファイルの名前（`/` 区切り）。
fn names(dir: &Path, prefix: &str, out: &mut Vec<String>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            names(&entry.path(), &format!("{name}/"), out)?;
        } else {
            out.push(name);
        }
    }
    Ok(())
}

fn copy(from: &Path, to: &Path) -> std::result::Result<(), Failed> {
    written(from, std::fs::copy(from, to).map(|_| ()))
}

/// スクリプトが、使うパッケージを先頭に書いているか（inline script metadata）。
fn lists_packages(script: &Path) -> bool {
    std::fs::read_to_string(script)
        .is_ok_and(|text| text.lines().any(|line| line.trim_end() == "# /// script"))
}

#[cfg(unix)]
fn is_executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata) -> bool {
    true
}
