//! 形状データの書き出しの API: `/geometry/export`。

use super::{ApiQuery, AppState, blocking};
use crate::error::ApiError;
use axum::Json;
use axum::extract::State;
use fune_service::dto::{GeometryExport, GeometryQuery};
use fune_service::geometry;

/// GET `/geometry/export?configuration=STOWED`
pub async fn export(
    State(s): State<AppState>,
    ApiQuery(q): ApiQuery<GeometryQuery>,
) -> Result<Json<GeometryExport>, ApiError> {
    blocking(&s, move |ws| geometry::export(ws, &q))
        .await
        .map(Json)
}
