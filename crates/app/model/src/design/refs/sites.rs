//! 参照の索引の語彙: 何が参照されるか（[`Referent`]）と、どこが参照しているか（[`RefSite`]）。索引の組み立ては親（`refs.rs`）。

use crate::design::{BudgetKind, EntityKind, LaunchInterface};
use crate::enum_text::enum_text;
use crate::path::PortRef;
use serde::{Deserialize, Serialize};

/// 参照される ID。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Referent<'a> {
    Part(&'a str),
    Group(&'a str),
    Mode(&'a str),
    /// フェーズの ID（`phases/<ID>.toml`）
    Phase(&'a str),
    /// 形態の ID（`configurations/<ID>.toml`）
    Configuration(&'a str),
    Net(&'a str),
    /// カタログ品の参照（`"local/rw_10mNms"`）
    Catalog(&'a str),
    /// カタログの名前（`[[catalog]]` の `name`。その出所の品の参照すべて。外すのを拒むための索引）
    CatalogSource(&'a str),
    /// 地上局の ID（`conditions/ground/<ID>.toml`）
    Station(&'a str),
    /// 種別の ID（定義の削除を拒むためと、名前の変更で書き換えるための索引）
    Kind(&'a str),
    /// 属性の ID（同上）
    Attribute(&'a str),
    /// ハーネス区間の ID（参照元は無い）
    Harness(&'a str),
    /// 解析ケースの ID
    Case(&'a str),
    /// 出典の ID（`sources/<ID>.toml`）
    Source(&'a str),
    /// マヌーバの ID
    Maneuver(&'a str),
    /// 通信の回線の名前（`analysis/comm.toml` の `[link.<名前>]`）
    Link(&'a str),
    /// 熱の節点の名前（`analysis/thermal.toml` の `[nodes]` のキー。部品の ID ではない）
    ThermalNode(&'a str),
}

enum_text! {
    /// ネットのポートの参照を持つキー（`nets/<ネット>.toml`）。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub enum NetEnd: "net end" {
        Source = "source",
        Master = "master",
    }
}

enum_text! {
    /// ハーネスの端のキー（`harness/<区間>.toml`）。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub enum HarnessEnd: "harness end" {
        From = "from",
        To = "to",
    }
}

/// 参照元 1 つ。どのファイルのどのキーかは store（`layout`）が決める。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefSite {
    /// モードの表の行（`modes/<モード>.toml` の `[states]`・`[eclipse]` のキー）
    ModeRow { mode: String },
    /// 形態の姿勢の行（`configurations/<形態>.toml` の `[pose]` のキー）
    ConfigurationPose { configuration: String },
    /// モードの関節の則の行（`modes/<モード>.toml` の `[joint]` のキー）
    ModeJoint { mode: String },
    /// 形態の関節の則の行（`configurations/<形態>.toml` の `[joint]` のキー）
    ConfigurationJoint { configuration: String },
    /// ネットの供給元・マスター（値はポートの参照 `port`）
    NetPort {
        net: String,
        end: NetEnd,
        port: PortRef,
    },
    /// ハーネスの端（値はポートの参照 `port`）
    HarnessPort {
        harness: String,
        end: HarnessEnd,
        port: PortRef,
    },
    /// 子部品の取付先（`part` の `mount.on`）
    MountOn { part: String },
    /// 配分のキー（`budget/allocation.toml` の `[<種類>.alloc]`）
    Allocation { kind: BudgetKind },
    /// 回線の部品（`analysis/comm.toml` の `[link.<回線>].part`）
    CommLink { link: String },
    /// 回線の衛星側アンテナの部品（`analysis/comm.toml` の `[link.<回線>].antenna`）
    CommLinkAntenna { link: String },
    /// 熱の節点に入れた部品（`analysis/thermal.toml` の `[nodes]` の `<節点> = [...]`）
    ThermalNode { node: String },
    /// 外面の表面材を書いた部品（`analysis/thermal.toml` の `[surface.<部品>]` のキー）
    ThermalSurface,
    /// 発熱の場所を書いた部品（`analysis/thermal.toml` の `[heat_node]` のキー）
    ThermalHeatNode,
    /// 面内の分け方を書いた部品（`analysis/thermal.toml` の `[subdivide.<部品>]` のキー）
    ThermalSubdivide,
    /// 部品の ID を節点の名前として書いた設定（既定の 1 部品 1 節点の節点。`[conductive.*]`・`[radiative.*]` の両端と
    /// `[heat_node]` の値）。部品の名前の変更が一緒に書き換える
    ThermalNodeName,
    /// 図の配置のノード（`view/<図>.toml` の `[nodes]` のキー）
    ViewNode { view: String },
    /// 図の手で引いた線のキー（`view/<図>.toml` の `[edge]` のキー。`key` はそのキーそのもの。部品の端・ネットを含む。
    /// キーの書式と書き換えは [`super::ViewEdgeKey`] だけが持つ）
    ViewEdge { view: String, key: String },
    /// 解析ケースのモード（`cases/<ケース>.toml` の `mode`）
    CaseMode { case: String },
    /// 電源の時間割合のキー（`analysis/power.toml` の `[mode_share]`）
    PowerModeShare,
    /// 電源のモードの並びの区間（`[[sequence]]` の `index` 番目の `mode`）
    PowerSequence { index: usize },
    /// 電源の名前付きのモードの並びの区間（`[[sequences.<名前>.segments]]` の `index` 番目の `mode`）
    PowerNamedSequence { sequence: String, index: usize },
    /// 電源の基本のモード（`analysis/power.toml` の `base_mode`）
    PowerBaseMode,
    /// 姿勢則のキー（`analysis/aocs.toml` の `[law]`）
    AttitudeLaw,
    /// 熱の環境条件のモード（`analysis/thermal.toml` の `[case.<条件>].mode`）
    ThermalCaseMode { case: String },
    /// 部品のポートのネット（`ports.<ポート>.net`）
    PortNet { part: String, port: String },
    /// ハーネスが通すネット（`nets`）
    HarnessNet { harness: String },
    /// 部品の選択中のカタログ品（`catalog`）
    PartCatalog { part: String },
    /// 部品のトレード候補（`candidates`）
    PartCandidate { part: String },
    /// ハーネスの線材（`wire`）
    HarnessWire { harness: String },
    /// 打ち上げ条件が選んだ品（`conditions/launch.toml` の `launcher`・`dispenser`）
    LaunchSelection { which: LaunchInterface },
    /// マヌーバのスラスタ（`maneuvers/<マヌーバ>.toml` の `thruster`）
    ManeuverThruster { maneuver: String },
    /// スラスタの部品が推薬を取るタンク（部品の属性 `tank` の値。`parts/<…>.toml` の `[attr.tank]`）
    PartTank { part: String },
    /// 部品の独自の属性が指す部品（属性定義の `references = "part"`。`tank` 以外。`parts/<…>.toml` の `[attr.<属性>]`）
    PartAttr { part: String, attr: String },
    /// 属性定義の `fov_axis`（視野の半角の属性が、どの方向の属性のまわりかを指す。`attributes/<属性>.toml`）
    AttributeFovAxis { attribute: String },
    /// マヌーバの噴射するモード（`[constraints].mode`）
    ManeuverMode { maneuver: String },
    /// 解析ケースのフェーズ（`cases/<ケース>.toml` の `phase`）
    CasePhase { case: String },
    /// 打ち上げ条件の形態（`conditions/launch.toml` の `configuration`）
    LaunchConfiguration,
    /// フェーズの形態（`phases/<フェーズ>.toml` の `configuration`）
    PhaseConfiguration { phase: String },
    /// フェーズが使うモード（`phases/<フェーズ>.toml` の `modes`）
    PhaseMode { phase: String },
    /// フェーズの姿勢則のキー（`phases/<フェーズ>.toml` の `[law]`）
    PhaseLaw { phase: String },
    /// 通信の解析が使う地上局（`analysis/comm.toml` の `stations`）
    CommStation,
    /// 要求の判定のキーが名指すエンティティ（`requirements/<要求>.toml` の `[verify].check` に入る部品・回線・局・熱の節点の名前。
    /// キーの書式は `sat_checkkey`。名前の変更ではキーを書き換える。`entity` は名指されている種類）
    RequirementCheck {
        requirement: String,
        entity: EntityKind,
    },
    /// 部品の種別（`kind`）
    PartKind { part: String },
    /// カタログ品の種別（`kind`。`item` は `local/rw_10mNms` の形）
    CatalogKind { item: String },
    /// 種別の継承元（`extends`）
    KindExtends { kind: String },
    /// 種別が挙げる属性（`required`・`optional`）
    KindAttribute { kind: String },
    /// 部品が値を書いた属性（`[attr.<ID>]`）
    PartAttribute { part: String },
    /// カタログ品が値を書いた属性
    CatalogAttribute { item: String },
    /// 共通設定の既定のケース（`analysis/common.toml` の `default_case`）
    CommonDefaultCase,
    /// 要求が量化するケース（`requirements/<要求>.toml` の `[quantify].cases`）
    RequirementCase { requirement: String },
    /// 部品の属性の値の出典（`[attr.<属性>]` の `from.source`。状態ごとのセルの出典も）
    PartValueSource { part: String, attr: String },
    /// カタログ品の属性の値の出典（`item` は `local/rw_10mNms` の形）
    CatalogValueSource { item: String, attr: String },
    /// カタログ品の既定の出典（`source`）
    CatalogItemSource { item: String },
    /// カタログ品のデータシートの出典（`datasheet`）
    CatalogItemDatasheet { item: String },
    /// 要求の出典（`source`）
    RequirementSource { requirement: String },
    /// マヌーバの前（`after`）
    ManeuverAfter { maneuver: String },
    /// 設計の軌道が巡航の軌道を取る遷移のマヌーバ（`conditions/orbit.toml` の `maneuver`）
    OrbitManeuver,
    /// フェーズの軌道が巡航の軌道を取る遷移のマヌーバ（`phases/<フェーズ>.toml` の `[orbit]` の `maneuver`）
    PhaseOrbitManeuver { phase: String },
    /// 通信の解析の下りの回線（`analysis/comm.toml` の `data_downlink`）
    CommDataDownlink,
    /// 追加の解析の入力（`tools/<解析>/tool.toml` の `[inputs]` の `input`。部品・属性・地上局・回線を名指すパス）
    ToolInput { tool: String, input: String },
    /// 承知済みの組の部品（`analysis/structure.toml` の `[[acknowledged]]` の `index` 番目の `first` / `second`）
    AcknowledgedPart { index: usize },
    /// 承知済みの組の形態（`analysis/structure.toml` の `[[acknowledged]]` の `index` 番目の `configuration`）
    AcknowledgedConfiguration { index: usize },
}
