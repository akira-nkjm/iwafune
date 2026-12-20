//! `fune report export` の図の記録（`.fune-report-figures`）。図ごとに「書いた内容のハッシュ」を持ち、
//! 今の内容がいずれかの記録と一致する図だけを消してよいものとして扱う。

use anyhow::Context;
use fune_service::dto::ReportExport;
use std::path::Path;

/// 前回の書き出しで書いた図の一覧を置くファイル名（出力先の直下。消してよい図の目印）。
pub(super) const MANIFEST: &str = ".fune-report-figures";

/// 記録を置き換えるときに先に書く一時ファイル（書き終えてから `MANIFEST` へ名前を変える）。
pub(super) const MANIFEST_TMP: &str = ".fune-report-figures.tmp";

/// 記録の 1 行（図の相対パスと、書いた内容のハッシュ。同じパスの行は複数あってよい（書いたことのある内容を、どれも受け入れる）。ハッシュの無い旧形式の行は `hash` が `None`）。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Owned {
    pub(super) rel: String,
    pub(super) hash: Option<String>,
}

/// 内容のハッシュ（記録の形式。16 進の小文字 64 桁）。
pub(super) fn content_hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// 今回書く図（`figs/*.svg`）の相対パスと、書く内容のハッシュ。
pub(super) fn written_figures(result: &ReportExport) -> Vec<(&str, String)> {
    result
        .files
        .iter()
        .filter(|f| f.path.starts_with("figs/") && f.path.ends_with(".svg"))
        .map(|f| (f.path.as_str(), content_hash(f.content.as_bytes())))
        .collect()
}

/// 記録の 1 行が「消してよい図」の形か（`figs/` の直下の `*.svg` だけ。記録が書き換えられても、これ以外は消さない）。
fn is_owned_figure(rel: &str) -> bool {
    let Some(name) = rel.strip_prefix("figs/") else {
        return false;
    };
    name.len() > ".svg".len()
        && name.ends_with(".svg")
        && !name.contains(['/', '\\', '\0'])
        && name != ".."
}

/// 記録の 1 行を読む（`<ハッシュ 64 桁> <パス>`。ハッシュの無いパスだけの行は旧形式。形の合わない行は捨てる）。
fn parse_manifest_line(line: &str) -> Option<Owned> {
    if let Some((hash, rel)) = line.split_once(' ')
        && hash.len() == 64
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && is_owned_figure(rel)
    {
        return Some(Owned {
            rel: rel.to_owned(),
            hash: Some(hash.to_ascii_lowercase()),
        });
    }
    is_owned_figure(line).then(|| Owned {
        rel: line.to_owned(),
        hash: None,
    })
}

/// 前回の記録（無ければ空）。
pub(super) fn read_manifest(dir: &Path) -> anyhow::Result<Vec<Owned>> {
    let path = dir.join(MANIFEST);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text.lines().filter_map(parse_manifest_line).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("Cannot read {}", path.display())),
    }
}

/// 記録を置き換える（一時ファイルに書き終えてから名前を変えるので、途中で止まっても前の記録か新しい記録のどちらかが残る）。
/// 一時ファイルは、先にあったもの（シンボリックリンクを含む）を、リンク先は触らずに消してから `create_new` で作る。
/// ハッシュの無い行（旧形式）は書かない。
pub(super) fn write_manifest(dir: &Path, figures: &[Owned]) -> anyhow::Result<()> {
    let mut text = String::new();
    for o in figures {
        if let Some(h) = &o.hash {
            text.push_str(&format!("{h} {}\n", o.rel));
        }
    }
    let tmp = dir.join(MANIFEST_TMP);
    let path = dir.join(MANIFEST);
    if std::fs::symlink_metadata(&tmp).is_ok() {
        std::fs::remove_file(&tmp).with_context(|| format!("Cannot remove {}", tmp.display()))?;
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .with_context(|| format!("Cannot write {}", tmp.display()))?;
    std::io::Write::write_all(&mut file, text.as_bytes())
        .with_context(|| format!("Cannot write {}", tmp.display()))?;
    drop(file);
    std::fs::rename(&tmp, &path).with_context(|| format!("Cannot write {}", path.display()))
}

/// 書いたときのままの普通のファイルか（シンボリックリンク・ディレクトリ・読めない・内容が違うものは「違う」）。
fn is_unchanged(path: &Path, hash: &str) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
        && std::fs::read(path).is_ok_and(|b| content_hash(&b) == hash)
}

/// 前回の記録にあって今回の出力に無い図のうち、書いたときのままのものを消す（ほかは消さず、記録から外す）。
/// 消せなかった図（記録に残すもの）と最初の失敗を返す。
pub(super) fn remove_stale_figures(
    dir: &Path,
    previous: &[Owned],
    current: &[(&str, String)],
) -> (Vec<Owned>, Option<anyhow::Error>) {
    let mut survivors = Vec::new();
    let mut failure = None;
    for o in previous {
        let Some(hash) = &o.hash else { continue };
        if current.iter().any(|(rel, _)| *rel == o.rel) || !is_unchanged(&dir.join(&o.rel), hash) {
            continue;
        }
        match std::fs::remove_file(dir.join(&o.rel)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                survivors.push(o.clone());
                failure.get_or_insert_with(|| {
                    anyhow::Error::new(e).context(format!("Cannot remove {}", o.rel))
                });
            }
        }
    }
    (survivors, failure)
}

/// 今回の図の記録の行（書く内容のハッシュ）。
fn owned_of(current: &[(&str, String)]) -> Vec<Owned> {
    current
        .iter()
        .map(|(rel, hash)| Owned {
            rel: (*rel).to_owned(),
            hash: Some(hash.clone()),
        })
        .collect()
}

/// 書く前に置く記録。前回の行は、今回書き直す図のものも含めて、すべて残し（書き直す前に失敗しても、ディスクに残る前の内容を後で回収できる）、
/// 今回書く内容のハッシュを足す（同じ行は重ねない）。
pub(super) fn planned_manifest(previous: &[Owned], current: &[(&str, String)]) -> Vec<Owned> {
    let mut planned: Vec<Owned> = Vec::new();
    for o in previous.iter().cloned().chain(owned_of(current)) {
        if o.hash.is_some() && !planned.contains(&o) {
            planned.push(o);
        }
    }
    planned
}

/// 書き終えた後の記録（今回の図は新しいハッシュだけ。消せずに残った図の行を加える）。
pub(super) fn final_manifest(current: &[(&str, String)], survivors: Vec<Owned>) -> Vec<Owned> {
    let mut kept = owned_of(current);
    kept.extend(survivors);
    kept
}
