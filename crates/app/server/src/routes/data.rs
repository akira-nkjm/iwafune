//! 外部データの API: `GET /data/status`・`POST /data/{id}/fetch`・`GET /data/space_weather`。

use super::ApiQuery;
use crate::error::ApiError;
use axum::Json;
use axum::extract::Path;
use fune_service::data;
use fune_service::dto::{DataStatus, SpaceWeatherLookup, SpaceWeatherQuery};
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use tokio::sync::Mutex;

/// 表の行の ID ごとの取得のロック（同じ行の取得だけを 1 件ずつにする。群の取得はその行すべてのロックを取る。
/// 一時ディレクトリは取得ごとに別なので、1 件の `gh` が戻らなくても、ほかのデータの取得は止まらない）。
static FETCH_LOCKS: std::sync::LazyLock<std::sync::Mutex<HashMap<String, Weak<Mutex<()>>>>> =
    std::sync::LazyLock::new(Default::default);

/// `id` のロック。使われていないロックは表から落とす（任意の文字列の ID で表が増え続けない）。
fn fetch_lock(id: &str) -> Arc<Mutex<()>> {
    let mut locks = FETCH_LOCKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(id).and_then(Weak::upgrade) {
        return lock;
    }
    let lock = Arc::new(Mutex::new(()));
    locks.insert(id.to_owned(), Arc::downgrade(&lock));
    lock
}

/// GET `/data/status`
pub async fn status() -> Result<Json<DataStatus>, ApiError> {
    run(data::data_status).await
}

/// POST `/data/{id}/fetch`（例: `/data/de440/fetch`）。ディレクトリから取り込む `--from` は CLI だけの選択肢
/// （サーバーのマシンの上の場所を HTTP から渡させない。CONTRIBUTING.md の例外）
pub async fn fetch(Path(id): Path<String>) -> Result<Json<DataStatus>, ApiError> {
    let guards = lock_datasets(&id).await;
    run(move || {
        // 要求が中断されても、取得の処理が終わるまでロックを保持する。
        let _guards = guards;
        data::fetch(&id, None)
    })
    .await
}

/// 取得 `id` が取る行（`data::dataset_ids`）のロックを、ID の順にすべて取る（順をそろえるので、群と単品が互いに待ち合って止まらない）。
async fn lock_datasets(id: &str) -> Vec<tokio::sync::OwnedMutexGuard<()>> {
    let mut ids = data::dataset_ids(id);
    ids.sort_unstable();
    ids.dedup();
    let mut guards = Vec::with_capacity(ids.len());
    for one in ids {
        guards.push(fetch_lock(one).lock_owned().await);
    }
    guards
}

/// GET `/data/space_weather?date=2003-10-29&activity=moderate`
pub async fn space_weather(
    ApiQuery(q): ApiQuery<SpaceWeatherQuery>,
) -> Result<Json<SpaceWeatherLookup>, ApiError> {
    run(move || data::space_weather::lookup(&q.date, q.activity.as_deref())).await
}

async fn run<T, F>(f: F) -> Result<Json<T>, ApiError>
where
    T: Send + 'static,
    F: FnOnce() -> fune_service::Result<T> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?
        .map(Json)
        .map_err(ApiError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 群の取得（`radiation`）は、その行の単品の取得が終わるまで待つ（同じ成果物を同時に取りに行かない）。
    #[tokio::test]
    async fn a_group_fetch_waits_for_a_fetch_of_one_of_its_rows() {
        let held = lock_datasets("ae8max").await;
        let group = tokio::spawn(async { lock_datasets("radiation").await.len() });
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert!(!group.is_finished(), "the group fetch waits");
        drop(held);
        assert!(group.await.unwrap() > 1);
    }

    #[test]
    fn fetch_locks_are_per_dataset() {
        let a = fetch_lock("de440");
        assert!(Arc::ptr_eq(&a, &fetch_lock("de440")));
        assert!(!Arc::ptr_eq(&a, &fetch_lock("space_weather")));
    }
}
