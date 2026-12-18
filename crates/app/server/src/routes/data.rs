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

/// データ ID ごとの取得のロック（同じデータの取得だけを 1 件ずつにする。一時ディレクトリは取得ごとに別なので、
/// 1 件の `gh` が戻らなくても、ほかのデータの取得は止まらない）。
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
    let guard = fetch_lock(&id).lock_owned().await;
    run(move || {
        // 要求が中断されても、取得の処理が終わるまでロックを保持する。
        let _guard = guard;
        data::fetch(&id, None)
    })
    .await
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

    #[test]
    fn fetch_locks_are_per_dataset() {
        let a = fetch_lock("de440");
        assert!(Arc::ptr_eq(&a, &fetch_lock("de440")));
        assert!(!Arc::ptr_eq(&a, &fetch_lock("space_weather")));
    }
}
