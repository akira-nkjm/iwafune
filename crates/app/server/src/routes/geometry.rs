//! 形状の API: `/geometry/export`（形状データの書き出し）・`/shapes/{file}`（部品の形状ファイル）。

use super::{ApiQuery, AppState, blocking};
use crate::error::ApiError;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::IntoResponse;
use fune_service::dto::{GeometryExport, GeometryQuery, SaveShapeQuery, SavedShapeFile};
use fune_service::{geometry, shape_file};

/// GET `/geometry/export?configuration=STOWED`
pub async fn export(
    State(s): State<AppState>,
    ApiQuery(q): ApiQuery<GeometryQuery>,
) -> Result<Json<GeometryExport>, ApiError> {
    blocking(&s, move |ws| geometry::export(ws, &q))
        .await
        .map(Json)
}

/// GET `/shapes/stt.glb`。中身は GLB のまま返す（ファイルを差し替えたら次の読み込みで見えるよう、キャッシュは使わせない）
pub async fn shape(
    State(s): State<AppState>,
    Path(file): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let bytes = blocking(&s, move |ws| shape_file::read(ws, &file)).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "model/gltf-binary"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    ))
}

/// POST `/shapes/stt.glb?replace=true`（本文は GLB そのもの）
pub async fn save_shape(
    State(s): State<AppState>,
    Path(file): Path<String>,
    ApiQuery(q): ApiQuery<SaveShapeQuery>,
    body: Bytes,
) -> Result<Json<SavedShapeFile>, ApiError> {
    blocking(&s, move |ws| shape_file::save(ws, &file, &body, q.replace))
        .await
        .map(Json)
}
