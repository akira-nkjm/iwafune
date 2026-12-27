//! 形状データの書き出しの型（`GET /geometry/export`、`fune geometry export`）。形式の説明は docs/geometry.md。

use fune_projection::geometry::GeometryPart;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 書き出しの依頼（`GET /geometry/export?configuration=STOWED`）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct GeometryQuery {
    /// この形態の配置で書き出す（省略は基準。無い形態は拒む）
    pub configuration: Option<String>,
}

/// 機体の形状データ。単位は SI、位置と姿勢は機体座標系。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct GeometryExport {
    /// 形式の名前（`fune-geometry`）
    pub format: String,
    /// 形式の版（0 は仮の版で、断りなく変わる）
    pub version: u32,
    /// プロジェクトの名前
    pub project: String,
    /// 設計の revision
    pub revision: String,
    /// 配置に使った形態（基準なら `null`）
    pub configuration: Option<String>,
    /// 全部品（ID の昇順）
    pub parts: Vec<GeometryPart>,
    /// 書かれていない寸法・質量と、書かれているのに読めない値
    pub missing: Vec<GeometryMissing>,
}

/// 書き出せなかった値 1 つ。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GeometryMissing {
    /// 部品の ID（部品の値でなければ `null`）
    pub part: Option<String>,
    /// 値のパス（例: `RW_X.size`）
    pub path: String,
    pub reason: String,
}

/// 形状ファイルの保存の依頼（`POST /shapes/{file}?replace=true`。中身は本文の GLB）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct SaveShapeQuery {
    /// 同じ名前の違う中身を置き換える
    pub replace: bool,
}

/// 保存した形状ファイル。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SavedShapeFile {
    /// `shapes/` の中の名前（属性 `shape_file` に書く値）
    pub file: String,
    /// 前にあった違う中身を置き換えたか
    pub replaced: bool,
}
