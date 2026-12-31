//! 軌道ビューアの表示（`GET /orbit/view`・`fune orbit view`）。ミッション全体の軌道の間引きサンプル・地上軌跡・蝕・印・天体・地上局・
//! 見方（フレーム）。位置と角度は描画のための数値（メートル・度。ビューアが拡大・縮小する）で、表示する量（周期・高度・期間など）は
//! `QuantityView`（整形済み）。サンプルの取り方と上限は `sat_analysis::orbit::view`。
//!
//! 時刻の取り方: 区間（`OrbitViewPhase`）の `path.t_s`・`eclipses[].start_s`・`end_s` は**その区間の始め（軌道の元期）からの秒**。
//! 区間の始め・終わり（`start_s`・`end_s`）、印（`events[].t_s`）、天体の位置の列（`bodies[].bodies[].path.t_s`）は
//! **ミッションの時計**（`OrbitView::epoch` からの秒）。区間の時刻を時計に直すのは `start_s` を足すだけ。

mod overlays;

pub use overlays::{
    OrbitViewDistances, OrbitViewEarthOverlay, OrbitViewEarthSight, OrbitViewFootprint,
    OrbitViewHiddenInterval, OrbitViewReadouts, OrbitViewStationVisibility,
    OrbitViewVisibilityInterval,
};

use super::QuantityView;
use fune_projection::MissingInput;
use sat_analysis::orbit::GeometrySpanBasis;
use sat_astro::ephem::CentralBody;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 日英の表示名（英語が無ければ `label_en` は `None`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewName {
    pub label: String,
    pub label_en: Option<String>,
}

/// サンプルの取り方の上限（`sat_analysis::orbit::view` の定数）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewLimits {
    /// 区間 1 つの点の数の上限（`max_turn_deg` ごとの点が収まる軌道）
    pub max_points: u32,
    /// 最初に期間を等分する区間の数
    pub base_intervals: u32,
    /// 点を足す向きの変わりの上限 [deg]
    pub max_turn_deg: f64,
    /// `max_points` に収まらない軌道（何周もする 1 回限りの軌道）の、点の数の上限
    pub many_turn_max_points: u32,
    /// `max_points` に収まらない軌道の、点の間の向きの変わり [deg]
    pub many_turn_deg: f64,
    /// 天体の位置の列の点の数の下限
    pub body_points: u32,
}

/// ビューアの見方。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum OrbitViewKind {
    /// 中心天体のまわりの 3 次元（`position_m`）
    Space,
    /// 地上軌跡（地球・月のまわりだけ）
    GroundTrack,
    /// 黄道面（日心の軌道だけ。`ecliptic_m`）
    Ecliptic,
}

/// 同じ中心天体を持つ区間のまとまりと、その見方。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewFrame {
    pub central: CentralBody,
    pub name: OrbitViewName,
    /// 意味のある見方（`Space` は常に先頭）
    pub views: Vec<OrbitViewKind>,
    /// この中心天体の区間（`OrbitView::phases` の添字）
    pub phases: Vec<u32>,
}

/// 区間の軌道の種類（軌道の出どころ）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum OrbitViewPhaseKind {
    /// ケプラー要素の周回軌道
    Orbit,
    /// 日付つきの遷移の巡航（通過があれば弧の連鎖）
    Transfer,
    /// 状態ベクトルの軌道
    State,
    /// ラグランジュ点（またはそのまわりのハロー軌道）
    Libration,
    /// 時刻ごとの状態の表の軌道
    Table,
}

/// 間引いた位置の列。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewPath {
    /// 区間の始めからの秒（昇順。先頭は 0、末尾は `span_s`）
    pub t_s: Vec<f64>,
    /// 中心天体からの位置 [m]（J2000 平均赤道の慣性座標）
    pub position_m: Vec<[f64; 3]>,
    /// 同じ位置の J2000 平均黄道の座標 [m]（中心天体が太陽のときだけ）
    pub ecliptic_m: Option<Vec<[f64; 3]>>,
    /// 取った期間 [s]（周期的な軌道は周期、1 回限りの軌道は期間）
    pub span_s: f64,
    /// 周期的な軌道か。真なら、この 1 周が区間の期間の中で繰り返す
    pub repeats: bool,
    /// 点の数の上限のために点の間の向きの変わりを `limits.many_turn_deg` より広げたときの、その角（広げていなければ `None`）
    pub coarse_turn: Option<QuantityView>,
    /// 1 周の長さの目安 [s]。周期的な軌道は周期、1 回限りの軌道は 1 周する時間の平均（1 周に満たなければ `None`）。
    /// 再生の速さの初めの値に使う
    pub revolution_s: Option<f64>,
    /// 各周回の始めの時刻（区間の始めからの秒。昇順で、先頭は 0）。始めの向きから中心のまわりを 1 周するごとに 1 つで、最後の周回は
    /// 途中で終わりうる。繰り返す軌道と 1 周に満たない軌道は 0 だけ
    pub revolution_starts_s: Vec<f64>,
}

/// 地上軌跡。日付変更線（経度 ±180°）で線分に分け、またぐ所は補間した境の点を両側に足す。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewGroundTrack {
    /// 線分ごとの点（経度 [deg]、緯度 [deg]）。経度は −180〜180、東が正
    pub segments: Vec<Vec<[f64; 2]>>,
    /// `segments` と同じ形の、各点の時刻（区間の始めからの秒。`path.t_s` と同じ軸）。軌道の点の間隔が長い所には、
    /// 地上軌跡だけの点が入る。日付変更線で足した境の点は、またぐ 2 点の間を
    /// 線形に補間した時刻（両側の線分で同じ値）。蝕の区間（`eclipses`）と直下点の時刻を、軌跡の上へ写すのに使う
    pub t_s: Vec<Vec<f64>>,
}

/// 量の範囲（最小と最大）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewRange {
    pub min: QuantityView,
    pub max: QuantityView,
}

/// 区間に属するマヌーバ（区間の軌道が取るマヌーバ。日付の無いマヌーバは時刻が決まらず印にならないので、ΔV を添えて名前だけ挙げる）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewManeuver {
    pub id: String,
    /// 表示名（無ければ ID）
    pub name: String,
    /// ΔV（`propulsion.maneuvers` の値。解析が回らない・このマヌーバが入らないときは `None`）
    pub delta_v: Option<QuantityView>,
}

/// 区間 1 つ（フェーズ。フェーズが無い設計は設計の軌道 1 つ）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewPhase {
    /// フェーズの ID（設計の軌道は `None`）
    pub id: Option<String>,
    /// フェーズの表示名（名前が無ければ ID。設計の軌道は `None`で、画面の語を使う）
    pub name: Option<String>,
    /// 軌道の表示名（軌道の設定の `label`）
    pub orbit_label: Option<String>,
    pub kind: OrbitViewPhaseKind,
    /// 中心天体（軌道を作れなかった区間は設計の中心天体）
    pub central: CentralBody,
    /// 区間の始め・終わりの日（ISO 8601、UTC）。軌道を作れなかった区間は `None`
    pub start: Option<String>,
    pub end: Option<String>,
    /// 区間の始め・終わり（ミッションの時計の秒）
    pub start_s: Option<f64>,
    pub end_s: Option<f64>,
    /// 区間の期間（軌道の 1 回限りの期間 → フェーズの `duration` → 1 周の順。`orbit.geometry` と同じ）
    pub duration: Option<QuantityView>,
    pub span_basis: Option<GeometrySpanBasis>,
    /// 周期（周期的な軌道だけ）
    pub period: Option<QuantityView>,
    /// 中心天体の赤道半径からの高度の範囲（中心天体が太陽でないとき。取った期間の全体の値で、描く点の間の近点も入る）
    pub altitude: Option<OrbitViewRange>,
    /// 中心の太陽からの距離の範囲（中心天体が太陽のとき）
    pub sun_distance: Option<OrbitViewRange>,
    pub path: Option<OrbitViewPath>,
    pub ground_track: Option<OrbitViewGroundTrack>,
    pub readouts: Option<OrbitViewReadouts>,
    pub earth_overlay: Option<OrbitViewEarthOverlay>,
    /// 地球への見通し（中心天体が太陽のときだけ）
    pub earth_sight: Option<OrbitViewEarthSight>,
    /// この区間に属するマヌーバ（区間の軌道設定が名指す `orbit.maneuver`。フェーズとマヌーバの関係はこれだけ。無ければ空）
    pub maneuvers: Vec<OrbitViewManeuver>,
    /// 軌道を作れなかった理由（不足入力）。作れたなら空
    pub missing: Vec<MissingInput>,
    /// 軌道は作れたがサンプルを取れなかったときの理由（英語の 1 文）
    pub error: Option<String>,
}

/// 蝕の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum OrbitViewEclipseKind {
    Umbra,
    Penumbra,
}

/// 蝕の区間（区間の位置の列を取った期間の中）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewEclipse {
    /// `OrbitView::phases` の添字
    pub phase: u32,
    /// 影を作る天体
    pub caster: CentralBody,
    pub kind: OrbitViewEclipseKind,
    /// 区間の始めからの秒（`path.t_s` と同じ軸）
    pub start_s: f64,
    pub end_s: f64,
    /// 始め・終わりの日（ISO 8601、UTC）
    pub start: String,
    pub end: String,
    pub duration: QuantityView,
}

/// 印の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum OrbitViewEventKind {
    /// 遷移の出発の噴射
    Maneuver,
    /// 途中の天体の通過（スイングバイ）
    Flyby,
    /// 遷移の到着
    Arrival,
}

/// マヌーバ・通過の印（日付つきの遷移だけ。日付の無いマヌーバは時刻が決まらないので含めない）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewEvent {
    /// マヌーバの ID
    pub id: String,
    /// マヌーバの表示名（無ければ ID）
    pub name: String,
    pub kind: OrbitViewEventKind,
    /// 日（ISO 8601、UTC）と、ミッションの時計の秒
    pub epoch: String,
    pub t_s: f64,
    /// この遷移を軌道にしている区間（`OrbitView::phases` の添字。どの区間も使っていなければ `None`）
    pub phase: Option<u32>,
    /// 通過・到着の天体（出発は出発の前の中心天体）
    pub body: CentralBody,
    pub body_name: OrbitViewName,
    /// 位置の基準の中心天体（区間の中心天体。区間が無ければ `None` で位置も無い）
    pub central: Option<CentralBody>,
    /// その日の `body` の位置（`central` から。区間の `path.position_m` と同じ座標）[m]
    pub position_m: Option<[f64; 3]>,
    /// 黄道の座標（`central` が太陽のとき）[m]
    pub ecliptic_m: Option<[f64; 3]>,
}

/// 天体の役割。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum OrbitViewBodyRole {
    /// フレームの中心天体（原点）
    Central,
    /// 太陽（中心天体でないとき）
    Sun,
    /// そのほか（惑星・通過や到着の天体）
    Other,
}

/// 天体の位置の列（ミッションの時計）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewBodyPath {
    /// ミッションの時計の秒（昇順）
    pub t_s: Vec<f64>,
    /// 中心天体からの位置 [m]（J2000 平均赤道）
    pub position_m: Vec<[f64; 3]>,
    /// 黄道の座標 [m]（フレームの中心天体が太陽のときだけ）
    pub ecliptic_m: Option<Vec<[f64; 3]>>,
}

/// 描く天体 1 つ。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewBody {
    pub body: CentralBody,
    pub name: OrbitViewName,
    pub role: OrbitViewBodyRole,
    /// 赤道半径（`si` が描画に使う [m]）
    pub radius: QuantityView,
    /// 位置の列（中心天体そのものは `None`）
    pub path: Option<OrbitViewBodyPath>,
}

/// フレームごとの描く天体。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewBodies {
    pub central: CentralBody,
    pub bodies: Vec<OrbitViewBody>,
}

/// 地上局（地球のまわりの軌道があるときだけ）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewStation {
    pub id: String,
    /// 表示名（無ければ ID）
    pub name: String,
    /// 測地緯度 [deg]、経度 [deg]（東が正）
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    /// 緯度・経度の表示値（CLI と GUI が同じ表記を使う。`*_deg` は描画用の数値）
    pub latitude: QuantityView,
    pub longitude: QuantityView,
    /// 地球固定座標の位置 [m]。
    pub position_ecef_m: [f64; 3],
    pub altitude: QuantityView,
    /// 運用できる最低仰角（可視範囲の描画用に度の数値も持つ）
    pub min_elevation: QuantityView,
    pub min_elevation_deg: f64,
}

/// 回転座標系の中の天体の役割。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum OrbitViewRotatingRole {
    /// 原点の天体（軌道の中心天体）
    Origin,
    /// 組のもう一方の天体（原点が副天体なら主天体が −x、原点が主天体なら副天体が +x にある）
    Partner,
    /// 原点の天体のまわりを回る天体（太陽–地球の座標系での月の軌跡。軌跡は公転 1 周）
    Companion,
}

/// 回転座標系の中の区間の軌跡。`position_m[i]` の時刻は `OrbitView::phases[phase].path.t_s[i]`（同じ添字。蝕の区間もその軸）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewRotatingPhase {
    /// `OrbitView::phases` の添字
    pub phase: u32,
    /// 原点（軌道の中心天体）からの位置 [m]（回転座標系の軸。`path.position_m` の 1 点ごとの回転）
    pub position_m: Vec<[f64; 3]>,
    /// 周期的な軌道の 1 周だけを取っている（回転座標系では軌道が閉じず、1 周の形は期間の全体を表さない）
    pub one_period_only: bool,
    /// 原点のまわりを回る天体（`bodies` の `Companion`）の、この区間の時刻での位置
    pub companions: Vec<OrbitViewCompanionPath>,
}

/// 区間の時刻での、原点のまわりを回る天体の位置（回転座標系の軸）。輪（`OrbitViewRotatingBody::path`）は公転 1 周だけなので、
/// 時刻の位置はこちらから引く。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewCompanionPath {
    pub body: CentralBody,
    /// 区間の始めからの秒（`path.t_s` と同じ軸、昇順。点は軌道のサンプルとは別）
    pub t_s: Vec<f64>,
    /// 原点からの位置 [m]
    pub position_m: Vec<[f64; 3]>,
}

/// 回転座標系の中の印（`OrbitView::events` の 1 つ）の位置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewRotatingMark {
    /// `OrbitView::events` の添字（名前・種類・時刻はそちら）
    pub event: u32,
    /// 原点からの位置 [m]（回転座標系の軸）
    pub position_m: [f64; 3],
}

/// 回転座標系の中の天体。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewRotatingBody {
    pub body: CentralBody,
    pub name: OrbitViewName,
    pub role: OrbitViewRotatingRole,
    /// 赤道半径（描画に使う [m]）
    pub radius: QuantityView,
    /// 原点からの位置の列（原点そのものは `None`。時刻はミッションの時計、軸は回転座標系。`ecliptic_m` は無い）。
    /// 原点・組のもう一方の天体は区間の期間の全体、原点のまわりを回る天体（`Companion`）は**公転 1 周**
    /// （見せる期間の始めから `orbital_period_s` 分。何周も重ねて太い帯にしない）
    pub path: Option<OrbitViewBodyPath>,
}

/// 2 天体が共に回る座標系（回転座標系）での見方。原点は区間の中心天体、x 軸は主天体から副天体へ、z 軸は副天体の公転の角運動量、
/// y 軸は z × x（右手系）。長さは m のまま。どの組を見せるかの規則は `sat_analysis::orbit::view::rotating_pairs`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitViewRotatingFrame {
    pub primary: CentralBody,
    pub secondary: CentralBody,
    /// 原点の天体（`primary` か `secondary`。見せる区間の中心天体）
    pub origin: CentralBody,
    /// 表示名（「太陽–地球 回転座標系」。天体名は語彙 `central_body`）
    pub name: OrbitViewName,
    /// この座標系で見せる区間（`OrbitView::phases` の順）
    pub phases: Vec<OrbitViewRotatingPhase>,
    /// この座標系の区間にある印
    pub marks: Vec<OrbitViewRotatingMark>,
    /// 原点・組のもう一方の天体・原点のまわりを回る天体（区間の期間の全体にわたる位置の列）
    pub bodies: Vec<OrbitViewRotatingBody>,
}

/// 軌道ビューアの表示全体。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OrbitView {
    /// ミッションの時計の原点（軌道を作れた区間の始めと印の日のうち最も早い日。ISO 8601、UTC。何も作れなければ `None`）
    pub epoch: Option<String>,
    pub frames: Vec<OrbitViewFrame>,
    /// 区間（フェーズの並びの順。フェーズが無い設計は設計の軌道 1 つ）
    pub phases: Vec<OrbitViewPhase>,
    pub eclipses: Vec<OrbitViewEclipse>,
    pub events: Vec<OrbitViewEvent>,
    pub bodies: Vec<OrbitViewBodies>,
    /// 回転座標系（見せる意味のある組だけ。規則は `sat_analysis::orbit::view::rotating_pairs`。無ければ空）
    pub rotating_frames: Vec<OrbitViewRotatingFrame>,
    pub stations: Vec<OrbitViewStation>,
    /// どの区間の軌道にも使われていない、日付の無いマヌーバ（実行の順。時刻が決まらず印にできないので、名前と ΔV だけ）
    pub undated_maneuvers: Vec<OrbitViewManeuver>,
    /// 地球の海岸線の折れ線（経度 [deg]、緯度 [deg]。描くためだけの粗い線。地球の地上軌跡がある区間が無ければ空）
    pub coastline: Vec<Vec<[f64; 2]>>,
    /// 同じ海岸線を、地球固定座標の軸の、半径 1 の球面の点にしたもの（3D の地球に描くため。`coastline` と同じ並び）
    pub coastline_unit_sphere: Vec<Vec<[f64; 3]>>,
    pub limits: OrbitViewLimits,
}
