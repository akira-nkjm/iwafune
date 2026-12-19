//! 共有カタログ（`[[catalog]] git = …`）の取得と更新（`fune catalog fetch|update`・`POST /catalog/fetch|update`）。
//! docs/model.md §12。
//!
//! 「外部データのキャッシュ」の例外として、ここだけがプロジェクトの `.fune/catalogs/` に書く（git で管理しない）:
//! 取得元の写し `<名前>/repo.git`（bare）と、commit ごとの中身 `<名前>/<commit>/`（`catalog/`・`sources/` の下の
//! `.toml` だけ。ディレクトリの下も）。読むのは fune-store（`catalog.lock` の commit のキャッシュ）。`catalog.lock` は store の書き込みで書く。
//!
//! | モジュール | 中身 |
//! |---|---|
//! | `git` | git の CLI（写しの作成・rev の解決・commit の取得・ファイルの取り出し） |
//! | `cache` | commit の中身をキャッシュに置く（一時ディレクトリ → 名前の変更） |
//! | `changes` | 前後の設計の共有の品の差分（変わった品と値） |

mod cache;
mod changes;
mod git;

use crate::dto::{CatalogFetchRequest, CatalogSyncEntry, CatalogSyncResult, CatalogUpdateRequest};
use crate::error::{Result, ServiceError};
use crate::workspace::{Workspace, store_error};
use fune_model::design::{CatalogLock, CatalogSource, LockedCatalog};
use fune_store::FileChange;
use fune_store::layout::LOCK_FILE;
use std::path::Path;

/// lock を合わせ、lock の commit を取得してキャッシュに置く（`fune catalog fetch`）。lock が fune.toml と合っていれば
/// commit を動かさない。無い・違う共有カタログは `rev` を解決して lock に書く（`locked` なら書かずに誤り）。
/// lock にあって fune.toml に無い記録は外す。
pub fn fetch(ws: &Workspace, req: &CatalogFetchRequest) -> Result<CatalogSyncResult> {
    sync(ws, None, req.locked)
}

/// 共有カタログ 1 つの lock を `rev` の今の commit に上げる（`fune catalog update <名前>`）。ほかは `fetch` と同じ。
/// 結果に変わった品と値の差分を入れる。
pub fn update(ws: &Workspace, req: &CatalogUpdateRequest) -> Result<CatalogSyncResult> {
    sync(ws, Some(&req.name), false)
}

fn sync(ws: &Workspace, target: Option<&str>, locked: bool) -> Result<CatalogSyncResult> {
    let root = ws.root();
    let _lock = fune_store::lock::ProjectLock::acquire(root, fune_ops::apply::LOCK_WAIT)
        .map_err(store_error)?;
    let (before, compared) = load_before(root, target)?;
    let design = &before.design;
    let old = design.catalog_lock.clone().unwrap_or_default();
    let mut lock = CatalogLock::default();
    let mut catalogs = Vec::new();
    for source in &design.project.catalogs {
        let Some(git) = source.shared_git() else {
            continue;
        };
        let previous = old.get(&source.name);
        let keep = previous
            .filter(|l| l.matches(source) && target != Some(source.name.as_str()))
            .map(|l| l.commit.as_str());
        if keep.is_none() && locked {
            return Err(not_locked(&source.name));
        }
        let commit = fetch_one(root, source, git, keep).map_err(|e| named(&source.name, e))?;
        catalogs.push(CatalogSyncEntry {
            name: source.name.clone(),
            git: git.to_owned(),
            rev: source.rev.clone(),
            commit: commit.clone(),
            previous: previous.map(|l| l.commit.clone()),
        });
        lock.catalogs.push(LockedCatalog {
            name: source.name.clone(),
            git: git.to_owned(),
            rev: source.rev.clone(),
            commit,
        });
    }
    let lock_changed = write_lock(root, before.files.get(LOCK_FILE), &lock, locked)?;
    let after = fune_store::load(root).map_err(store_error)?;
    Ok(CatalogSyncResult {
        catalogs,
        lock_changed,
        // 古い版を読めなかったときは、差分を取らない（全部が「追加」に見えるのを避ける）
        items: if compared {
            changes::between(&before.design, &after.design)
        } else {
            Vec::new()
        },
        items_compared: compared,
    })
}

/// 取得・更新の前の設計と、その共有の品を新しい版と比べられるか。`update` の名前が共有カタログでなければ、何も取得せずに誤り。
/// `fetch`（target なし）は、読めないキャッシュを飛ばして読む（取得が作り直す道）。飛ばした・lock の commit のキャッシュが無いなら
/// 古い版を読めていないので、比べられない（`false`）。`update` は古い版との差分を取るので、読めないキャッシュは誤りにする。さらに、
/// lock の commit のキャッシュが無い（修復を途中でやめた・`.fune/` を持たない clone など）共有カタログは、更新しないものも含めて
/// 先にその commit を取得して置いてから読む（差分は共有カタログ全部を比べるため）。置けなかったものがあれば比べられない（`false`）。
fn load_before(root: &Path, target: Option<&str>) -> Result<(fune_store::Snapshot, bool)> {
    let Some(name) = target else {
        return match fune_store::load(root) {
            Ok(snapshot) => {
                let compared = locked_caches_present(root, &snapshot.design);
                Ok((snapshot, compared))
            }
            Err(_) => fune_store::load_lenient(root)
                .map(|snapshot| (snapshot, false))
                .map_err(store_error),
        };
    };
    let snapshot = fune_store::load(root).map_err(store_error)?;
    // 無い名前は、古い版の置き直し（取得）を始める前に拒む
    ensure_shared(&snapshot.design, name)?;
    let restore = restore_locked(root, &snapshot.design);
    let compared = restore.missing == 0;
    if restore.restored > 0 {
        return Ok((fune_store::load(root).map_err(store_error)?, compared));
    }
    Ok((snapshot, compared))
}

/// `name` が共有カタログ（`git` のある `[[catalog]]`）か。違えば見つからない誤り。
fn ensure_shared(design: &fune_model::Design, name: &str) -> Result<()> {
    if design
        .project
        .catalogs
        .iter()
        .any(|c| c.name == name && c.shared_git().is_some())
    {
        Ok(())
    } else {
        Err(ServiceError::not_found("shared catalog", name))
    }
}

/// lock に記録のある共有カタログの commit が、どれもキャッシュにあるか（無いものは、古い版を読めていない）。
fn locked_caches_present(root: &Path, design: &fune_model::Design) -> bool {
    locked_shared(design).all(|(source, locked)| cache::exists(root, &source.name, &locked.commit))
}

/// 共有カタログと、その lock の記録（記録のあるものだけ）。
fn locked_shared(
    design: &fune_model::Design,
) -> impl Iterator<Item = (&CatalogSource, &LockedCatalog)> {
    design.project.catalogs.iter().filter_map(|source| {
        source.shared_git()?;
        let locked = design.catalog_lock.as_ref()?.get(&source.name)?;
        Some((source, locked))
    })
}

/// [`restore_locked`] の結果（置き直した数と、置き直せなかった数）。
struct Restored {
    restored: usize,
    missing: usize,
}

/// lock の commit のキャッシュが無い共有カタログを、lock に記録した取得元から取得して置く。取得元を `fune.toml` で
/// 変えたあとでも、古い版は lock の取得元にある。取得元にも写しにも無い（消された・繋がらない）ものは置けないので数える
/// （ここでは止めない。更新するカタログは、古い版が手に入らなくても新しい版へ進める。更新しないカタログは固定 commit の
/// ままなので、後の `sync` がその取得に失敗すれば誤りになる）。`fune.toml` が別の取得元を指していても、lock の取得元に繋ぐ
/// （lock は `fune.toml` と同じリポジトリで管理する、fune が書いたファイル）。
fn restore_locked(root: &Path, design: &fune_model::Design) -> Restored {
    let mut out = Restored {
        restored: 0,
        missing: 0,
    };
    for (source, locked) in locked_shared(design) {
        if cache::exists(root, &source.name, &locked.commit) {
            continue;
        }
        match fetch_one(root, source, &locked.git, Some(&locked.commit)) {
            Ok(_) => out.restored += 1,
            Err(_) => out.missing += 1,
        }
    }
    out
}

/// 共有カタログ 1 つを取得してキャッシュに置き、commit を返す。`keep` は動かさない lock の commit。
/// 既にキャッシュにあれば git を呼ばない（取得元に繋がらなくても読める）。
fn fetch_one(root: &Path, source: &CatalogSource, git: &str, keep: Option<&str>) -> Result<String> {
    let name = source.name.as_str();
    fune_model::id::validate_entity_id(name)
        .map_err(|e| ServiceError::InvalidInput(e.to_string()))?;
    if let Some(commit) = keep
        && cache::exists(root, name, commit)
    {
        return Ok(commit.to_owned());
    }
    // 取得元の写しも、キャッシュの置き場も、プロジェクトの外を指すリンクの先には置かない
    cache::ensure_not_linked(root, fune_store::layout::shared_catalog_mirror(name))?;
    let mirror = git::Mirror::open(&root.join(fune_store::layout::shared_catalog_mirror(name)))?;
    let commit = match keep {
        Some(commit) => {
            mirror.ensure(git, commit)?;
            commit.to_owned()
        }
        None => mirror.resolve(git, source.rev.as_deref())?,
    };
    cache::extract(root, name, &mirror, &commit)?;
    Ok(commit)
}

/// lock の本文が変わるなら書く（書いたら true）。`locked` なら書かずに誤り。
fn write_lock(
    root: &Path,
    current: Option<&str>,
    lock: &CatalogLock,
    locked: bool,
) -> Result<bool> {
    if current.is_none() && lock.catalogs.is_empty() {
        return Ok(false);
    }
    let text = fune_store::write::project::catalog_lock_text(lock).map_err(store_error)?;
    if current == Some(text.as_str()) {
        return Ok(false);
    }
    if locked {
        return Err(ServiceError::InvalidInput(
            "catalog.lock does not match fune.toml, so --locked will not rewrite it. Run `fune catalog fetch` and commit catalog.lock".into(),
        ));
    }
    let change = FileChange {
        path: LOCK_FILE.to_owned(),
        before: current.map(str::to_owned),
        after: Some(text),
    };
    fune_store::write::commit(root, &[change]).map_err(store_error)?;
    Ok(true)
}

fn not_locked(name: &str) -> ServiceError {
    ServiceError::InvalidInput(format!(
        "catalog.lock for shared catalog `{name}` is missing or does not match fune.toml, so --locked cannot fetch it. Run `fune catalog fetch` and commit catalog.lock"
    ))
}

/// 取得の誤りに共有カタログの名前を付ける。
fn named(name: &str, e: ServiceError) -> ServiceError {
    match e {
        ServiceError::Data(message) => {
            ServiceError::Data(format!("Shared catalog `{name}`: {message}"))
        }
        other => other,
    }
}
