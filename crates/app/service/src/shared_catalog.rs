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
//! | `pipes` | git のパイプを読み書きするスレッドと、残ったスレッドの数の上限 |
//! | `changes` | 前後の設計の共有の品の差分（変わった品と値） |

mod cache;
mod changes;
mod git;
mod pipes;

use crate::dto::{CatalogFetchRequest, CatalogSyncEntry, CatalogSyncResult, CatalogUpdateRequest};
use crate::error::{Result, ServiceError};
use crate::workspace::{Workspace, store_error};
use fune_model::design::{CatalogLock, CatalogSource, LockedCatalog};
use fune_store::FileChange;
use fune_store::layout::LOCK_FILE;
use std::collections::BTreeSet;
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
    let Before {
        snapshot: before,
        compared,
        missing,
    } = load_before(root, target)?;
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
    // 古い版を読めていない共有カタログの commit が動いていたら、変わった品を全部は並べられない
    let compared = compared
        && catalogs
            .iter()
            .all(|c| c.previous.as_ref() == Some(&c.commit) || !missing.contains(&c.name));
    Ok(CatalogSyncResult {
        catalogs,
        lock_changed,
        // 古い版を読めなかったときは、差分を取らない（全部が「追加」に見えるのを避ける）
        items: if compared {
            changes::between(&before.design, &after.design, &missing)
        } else {
            Vec::new()
        },
        items_compared: compared,
    })
}

/// 取得・更新の前の設計。
struct Before {
    snapshot: fune_store::Snapshot,
    /// 共有の品を新しい版と比べられるか（`fetch` の前に、前の lock の commit のキャッシュが無い・読めないものがあれば偽）。
    compared: bool,
    /// 古い版のキャッシュが無いまま読んだ共有カタログの名前（`update` のとき。差分に入れない）。
    missing: BTreeSet<String>,
}

/// 取得・更新の前の設計を読む。`update` の名前が共有カタログでなければ、何も取得せずに誤り。
/// `fetch`（target なし）は、読めないキャッシュを飛ばして読む（取得が作り直す道）。飛ばした・lock の commit のキャッシュが無いなら
/// 古い版を読めていないので、比べられない。`update` は古い版との差分を取るので、読めないキャッシュは誤りにする。さらに、
/// 更新する共有カタログの lock の commit がキャッシュに無ければ（修復を途中でやめた・`.fune/` を持たない clone など）、先に
/// 取得して置いてから読む。ほかの共有カタログの古い版は取得しない（プロジェクトのロックを持つ間に、更新と関係のない古い取得元を
/// 待たないため。#755）。
fn load_before(root: &Path, target: Option<&str>) -> Result<Before> {
    let Some(name) = target else {
        let (snapshot, compared) = match fune_store::load(root) {
            Ok(snapshot) => {
                let compared = missing_caches(root, &snapshot.design).is_empty();
                (snapshot, compared)
            }
            Err(_) => (fune_store::load_lenient(root).map_err(store_error)?, false),
        };
        return Ok(Before {
            snapshot,
            compared,
            missing: BTreeSet::new(),
        });
    };
    let mut snapshot = fune_store::load(root).map_err(store_error)?;
    // 無い名前は、古い版の置き直し（取得）を始める前に拒む
    ensure_shared(&snapshot.design, name)?;
    if restore_locked(root, &snapshot.design, name) {
        snapshot = fune_store::load(root).map_err(store_error)?;
    }
    let missing = missing_caches(root, &snapshot.design);
    Ok(Before {
        snapshot,
        compared: true,
        missing,
    })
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

/// lock に記録があるのに、その commit がキャッシュに無い共有カタログの名前（古い版を読めていないもの）。
fn missing_caches(root: &Path, design: &fune_model::Design) -> BTreeSet<String> {
    locked_shared(design)
        .filter(|(source, locked)| !cache::exists(root, &source.name, &locked.commit))
        .map(|(source, _)| source.name.clone())
        .collect()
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

/// 更新する共有カタログ `name` の lock の commit がキャッシュに無ければ、lock に記録した取得元から取得して置く（置いたら true）。
/// 取得元を `fune.toml` で変えたあとでも、古い版は lock の取得元にある（lock は `fune.toml` と同じリポジトリで管理する、
/// fune が書いたファイル）。取得元にも写しにも無い（消された・繋がらない）ときは置けないが、古い版が手に入らなくても
/// 新しい版へは進めるので、ここでは止めない。
fn restore_locked(root: &Path, design: &fune_model::Design, name: &str) -> bool {
    locked_shared(design)
        .find(|(source, _)| source.name == name)
        .is_some_and(|(source, locked)| {
            !cache::exists(root, name, &locked.commit)
                && fetch_one(root, source, &locked.git, Some(&locked.commit)).is_ok()
        })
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
    let mirror = git::Mirror::open(
        &root.join(fune_store::layout::shared_catalog_mirror(name)),
        pipes::PipeThreads::of_project(root),
    )?;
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
