//! 軌道ビューワーの自転・可視・読み出し。

use super::OrbitViewRange;
use crate::dto::QuantityView;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 軌道の `path.t_s` と同じ添字で引く読み出し。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewReadouts {
    /// 日付（ISO 8601、UTC）。
    pub dates: Vec<String>,
    /// 中心天体の赤道半径からの高度（中心天体が太陽のときは `None`。太陽からの距離は `distances`）。
    pub altitude: Option<Vec<String>>,
    /// 遠方の軌道での太陽・地球までの距離。表示単位も含む。
    pub distances: Option<OrbitViewDistances>,
}

/// 軌道と同じ添字の整形済みの距離と光の伝搬時間（範囲は期間の全体）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewDistances {
    pub sun: Vec<String>,
    pub earth: Vec<String>,
    /// 地球までの片道の光の伝搬時間。
    pub light_time: Vec<String>,
    /// 取った期間の全体での、地球までの距離の範囲。
    pub earth_range: OrbitViewRange,
    /// 取った期間の全体での、片道の光の伝搬時間の範囲。
    pub light_time_range: OrbitViewRange,
}

/// 日心の軌道の、地球への見通し。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewEarthSight {
    /// 地球が太陽に隠れて見えない区間（時刻の順。空ならいつも見える）
    pub hidden: Vec<OrbitViewHiddenInterval>,
}

/// 地球が見えない区間（軌道と同じくフェーズの開始からの秒と、日付 [ISO 8601、UTC]）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewHiddenInterval {
    pub start_s: f64,
    pub end_s: f64,
    pub start: String,
    pub end: String,
    pub duration: QuantityView,
}

/// 地球まわりの表示用データ。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewEarthOverlay {
    /// 固定座標を慣性座標へ回す z 軸の角 [rad]。軌道と同じ添字、周回で折り返さない。
    pub rotation_rad: Vec<f64>,
    pub visibility: Vec<OrbitViewStationVisibility>,
    /// 可視を求められなかった理由。
    pub visibility_error: Option<String>,
    /// 最低仰角ごとの可視範囲。
    pub footprints: Vec<OrbitViewFootprint>,
    /// 地図の輪郭座標の 1 度あたりの描画単位。
    pub map_units_per_deg: u32,
}

/// サンプルした期間の局ごとの可視。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewStationVisibility {
    pub station_id: String,
    pub intervals: Vec<OrbitViewVisibilityInterval>,
    pub total_visible: QuantityView,
}

/// 可視の区間（軌道と同じくフェーズの開始からの秒）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewVisibilityInterval {
    pub start_s: f64,
    pub end_s: f64,
    pub max_elevation: QuantityView,
}

/// 同じ最低仰角を持つ局の可視範囲（球の近似）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewFootprint {
    pub station_ids: Vec<String>,
    /// 直下点から縁までの角 [rad]。軌道と同じ添字。
    pub radius_rad: Vec<f64>,
    /// SVG の折れ線。x は東経、y は北緯。日付変更線で分割済み。軌道と同じ添字。
    pub map_outline: Vec<String>,
}
