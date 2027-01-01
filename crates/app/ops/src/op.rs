//! Op の型。編集の唯一の入口。CLI のコマンドも GUI の操作もこれに変換する。
//!
//! JSON では `{ "op": "set_value", ... }` の形（`op` が種類）。
//!
//! [`Op`] は 1 つの列挙型（serde の `tag = "op"` と ts-rs の出力を変えずに、変種を複数のファイルへ分けることはできない）。
//! 変種が使う小さな型は `types`。どの変種をどのモジュールが解釈するかは `plan::dispatch`（変種を足すとそこがコンパイルできなくなる）。

use fune_model::design::{
    AttributeDef, Case, CatalogField, DataTable, FindingKind, Harness, Joint, JointOverride,
    JointOverrideSite, KindDef, LinkDirection, Maneuver, Maturity, ModeSegment, ModeWhen,
    MountLoad, Net, NetField, PartField, Phase, Pose, ProjectField, RecordKind, RecordValue,
    Requirement, Source, StartRef,
};
use fune_model::value::{Provenance, Quantity, Quaternion, SettingValue, Value, Vector3};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use types::{ModeCell, ModePosition, ViewNodePos};

mod types;

/// 編集 1 件。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    // ---- 部品
    /// 部品を足す。`group` は親のグループ（無ければ作る）か組立品の部品。無ければ `parts/` の直下。
    /// `group_under` は `group` の祖先の ID の列（外側から。例: 系 `aocs` の下のグループ `RW` なら `["aocs"]`）。
    /// 空でなければ、`group` はその連鎖の下のグループとして（無ければ作って）使う。
    /// `catalog` か `kind` のどちらかが要る。モードには `mode_state`（既定は種別の `off`）で 1 行ずつ足す。
    CreatePart {
        id: String,
        #[serde(default)]
        group: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        group_under: Vec<String>,
        #[serde(default)]
        catalog: Option<String>,
        #[serde(default)]
        kind: Option<String>,
        #[serde(default)]
        count: Option<u32>,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        mode_state: Option<String>,
    },
    /// 部品を消す。モードの行（`[states]`・`[eclipse]`）と配分のキーは一緒に消す。子部品を持つ組立品は拒む。
    /// ネットの端・ハーネス・取付・図・解析の設定などの参照は書き換えず、参照先が無くなる検査の誤り（`ref.*`）で計画ごと拒む。
    RemovePart {
        id: String,
    },
    /// 部品の名前を変える（modes・nets の source / master・harness・取付・配分・設定の参照も書き換える）。
    RenamePart {
        id: String,
        to: String,
    },
    /// 系の下の入れ子のフォルダ（グループ）の名前を変える。`parts/` の下のディレクトリを移し、図の配置の参照も書き換える。
    /// 最上位のフォルダは系の ID なので、系の ID 以外には変えられない（`fune check` の error）。
    RenameGroup {
        id: String,
        to: String,
    },
    /// 部品を別のグループ（または組立品）へ移す。`to` が None なら `parts/` の直下。
    /// `under` は `to` の祖先の ID の列（外側から。例: 系 `aocs` の下のグループ `RW` なら `["aocs"]`）。
    /// 空でなければ `to` はその連鎖の下のグループとして使い、無ければ作る（途中の段も）。
    /// 連鎖の先頭は既存のノードで、新しいグループは別のグループの下にしか作れない。
    MovePart {
        id: String,
        #[serde(default)]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        under: Vec<String>,
    },
    /// 属性の値を書く（`state` があれば状態ごとの値の 1 セル）。
    SetValue {
        part: String,
        attr: String,
        #[serde(default)]
        state: Option<String>,
        value: Value,
        #[serde(default)]
        from: Option<Provenance>,
    },
    /// 属性の上書きを消す（`state` があればそのセルだけ）。
    UnsetValue {
        part: String,
        attr: String,
        #[serde(default)]
        state: Option<String>,
    },
    /// 型付きのフィールドを書く。
    SetField {
        part: String,
        field: PartField,
    },
    /// 取付と姿勢。`on` が None なら取付を外す（機体の根になる。このとき `position`・`orientation` は機体座標での根の姿勢）。
    /// `configuration` があれば、取付は変えずに、その形態の `[pose.<部品>]` へ姿勢（`position`・`orientation`）だけを
    /// 丸ごと書く（部品自身の `[pose]` は変えない）。このとき `on`・`point` は、書くなら部品の取付と同じでなければならない
    /// （形態ごとの付け替えはできない）。取付の無い部品（根）の姿勢は機体座標での姿勢（形態の中でも同じ）。位置も姿勢も無ければ拒む（上書きを消すのは `UnsetConfigurationPose`）。
    Place {
        part: String,
        #[serde(default)]
        on: Option<String>,
        #[serde(default)]
        point: Option<String>,
        #[serde(default)]
        position: Option<Vector3>,
        #[serde(default)]
        orientation: Option<Quaternion>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        configuration: Option<String>,
    },
    /// `[mount.load]` を丸ごと書く（None なら消す）。
    SetMountLoad {
        part: String,
        #[serde(default)]
        load: Option<MountLoad>,
    },
    /// ポートのネット所属（`net` が None なら外す）。
    SetPort {
        part: String,
        port: String,
        #[serde(default)]
        net: Option<String>,
    },
    /// 取付点を書く（`pose` が None なら消す）。
    SetMountPoint {
        part: String,
        point: String,
        #[serde(default)]
        pose: Option<Pose>,
    },
    /// 1 軸の関節 `[joint]` を丸ごと書く（`joint` が None なら外し、形態とモードにある則の上書きも消す。書かれた姿勢は変えない）。
    SetJoint {
        part: String,
        #[serde(default)]
        joint: Option<Joint>,
    },
    /// 関節の則の上書き（形態かモードの `[joint.<部品>]`）を書く。`joint` が None なら消す（無ければ拒む）。
    /// 置き換わるのは則だけで、回転軸と動ける範囲は部品の `[joint]` のもの。
    SetJointOverride {
        part: String,
        site: JointOverrideSite,
        #[serde(default)]
        joint: Option<JointOverride>,
    },
    // ---- カタログ品（このプロジェクトの `catalog/` だけ。共有カタログは読み取り専用）
    /// カタログ品を足す。`id` は `local/rw_30mNms`（カタログ名を省けば最初の `path` のカタログ）。
    /// `copy_from_part` があれば、その部品の今の値（カタログ値＋上書き）とポートの雛形を写す。
    CreateCatalogItem {
        id: String,
        kind: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        label_en: Option<String>,
        #[serde(default)]
        maturity: Option<Maturity>,
        #[serde(default)]
        copy_from_part: Option<String>,
        /// 置くディレクトリ（カタログのディレクトリからの相対。`a/b`。省けばカタログの直下。読み方は `fune_store::layout::parse_subdir`）
        #[serde(default)]
        #[ts(optional = nullable)]
        dir: Option<String>,
    },
    /// カタログ品の属性の値を書く（`state` があれば状態ごとの値の 1 セル）。
    SetCatalogValue {
        item: String,
        attr: String,
        #[serde(default)]
        state: Option<String>,
        value: Value,
        #[serde(default)]
        from: Option<Provenance>,
    },
    /// カタログ品の属性の値を消す。
    UnsetCatalogValue {
        item: String,
        attr: String,
        #[serde(default)]
        state: Option<String>,
    },
    /// カタログ品の型付きのフィールドを書く。
    SetCatalogField {
        item: String,
        field: CatalogField,
    },
    /// カタログ品を消す（部品・ハーネスから参照されていれば拒む）。
    RemoveCatalogItem {
        id: String,
    },
    /// カタログ品の名前を変える（部品の catalog・candidates、ハーネスの wire も書き換える）。
    RenameCatalogItem {
        from: String,
        to: String,
    },
    /// カタログ品を別のディレクトリへ移す（`dir` はカタログのディレクトリからの相対。`.` ならカタログの直下）。ID・参照は変わらない。
    MoveCatalogItem {
        item: String,
        dir: String,
    },
    // ---- カタログの出所（fune.toml の `[[catalog]]`）
    /// 共有カタログ（`[[catalog]] name = … git = … rev = …`）を足す。取得はしない（`fune catalog fetch`）。
    /// 名前は ID の規則に従い、既にあるカタログ（`path` のものも）と重ならないこと。`git` は空にできない。
    #[serde(alias = "add_catalog_source")]
    CreateCatalogSource {
        name: String,
        git: String,
        #[serde(default)]
        rev: Option<String>,
    },
    /// 共有カタログを外す（`git = …` のものだけ。部品・ハーネスがその品を参照していれば拒む）。
    /// catalog.lock の記録は次の `fune catalog fetch` が外す。
    RemoveCatalogSource {
        name: String,
    },
    // ---- 定義
    /// 属性定義を足す（次元と許可単位を検査する）。
    CreateAttribute {
        def: AttributeDef,
    },
    /// 種別定義を足す。
    CreateKind {
        def: KindDef,
    },
    /// プロジェクト独自の属性定義を丸ごと置き換える（`def.id` が対象。組み込みは不可）。既存の値が合わなくなる編集は検査で拒む。
    #[serde(alias = "update_attribute")]
    ReplaceAttribute {
        def: AttributeDef,
    },
    /// プロジェクト独自の種別定義を丸ごと置き換える（`def.id` が対象。組み込みは不可）。
    #[serde(alias = "update_kind")]
    ReplaceKind {
        def: KindDef,
    },
    /// プロジェクト独自の属性定義を消す（種別が挙げているか、部品・カタログ品が値を書いていれば拒む。組み込みは不可）。
    #[serde(alias = "delete_attribute")]
    RemoveAttribute {
        id: String,
    },
    /// プロジェクト独自の種別定義を消す（部品・カタログ品が使っているか、ほかの種別が継承していれば拒む。組み込みは不可）。
    #[serde(alias = "delete_kind")]
    RemoveKind {
        id: String,
    },
    /// プロジェクト独自の属性定義の名前を変える（種別の `required` / `optional`・部品とカタログ品の属性の値のキーも書き換える）。
    /// 組み込みは不可。共有カタログの品がその属性の値を持っていれば、書き換えられないので拒む。
    RenameAttribute {
        id: String,
        to: String,
    },
    /// プロジェクト独自の種別定義の名前を変える（部品とカタログ品の `kind`・ほかの種別の `extends` も書き換える）。
    /// 組み込みは不可。共有カタログの品がその種別を使っていれば、書き換えられないので拒む。
    RenameKind {
        id: String,
        to: String,
    },
    // ---- モード
    /// モードを足す（`copy_from` があればその表を写す）。`fill` があれば、状態の語彙にその状態がある部品の全部に
    /// その状態（時間割合なし）を入れる（`copy_from` とは一緒に使えない。語彙にその状態が無い部品は未指定のまま）。
    CreateMode {
        id: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        copy_from: Option<String>,
        #[serde(default)]
        fill: Option<String>,
    },
    RemoveMode {
        id: String,
    },
    /// モードの名前を変える（ケース・解析の設定の参照も書き換える）。
    RenameMode {
        id: String,
        to: String,
    },
    /// モードを指定した相対位置へ移す。
    MoveMode {
        id: String,
        position: ModePosition,
    },
    /// モードの最長継続時間（None で削除）。
    SetModeDuration {
        mode: String,
        duration: Option<fune_model::value::Quantity>,
    },
    /// モードの時刻の指定（最長継続時間の評価で使う時間帯 `when` と、開始の基準 `start`）。どちらも None なら指定を消す。
    SetModeTiming {
        mode: String,
        #[serde(default)]
        when: Option<ModeWhen>,
        #[serde(default)]
        start: Option<StartRef>,
    },
    /// 電源のモードの並びを名前付きで丸ごと書く（`analysis/power.toml` の `[sequences.<名前>]`）。無ければ作る。
    /// 従来の名前の無い `[[sequence]]` は `default` の並びなので、`default` を書くと `[[sequence]]` は消える（移行）。
    /// 使う並びの選択は `SetSetting` の `analysis.power.active_sequence`。
    SetSequence {
        name: String,
        /// 並びの先頭の位置（蝕の出入り + オフセット）。None なら解析の始め
        #[serde(default)]
        anchor: Option<StartRef>,
        segments: Vec<ModeSegment>,
    },
    /// 電源のモードの並びを消す（使う並びだった場合は選択も外す）。
    RemoveSequence {
        name: String,
    },
    /// 幾何の所見（`structure.interference` の箱の重なり、`structure.cone_clearance` の円錐に入る部品）を、理由つきで承知済みとして記録する
    /// （`analysis/structure.toml` の `[[acknowledged]]`）。所見は解析の出力に残り、判定が警告にならないだけ。
    /// `first`・`second` は重なっている 2 つの部品（順序は問わない）か、円錐の担い手と円錐に入る部品（この順）。
    /// `configuration` を指せばその形態だけに効く（無ければすべての形態と基準の配置）。同じ組・同じ形態があれば理由を書き換える。
    Acknowledge {
        finding: FindingKind,
        first: String,
        second: String,
        #[serde(default)]
        #[ts(optional = nullable)]
        configuration: Option<String>,
        reason: String,
    },
    /// 承知を取り消す（同じ組・同じ形態の承知を消す。無ければ拒む）。
    Unacknowledge {
        finding: FindingKind,
        first: String,
        second: String,
        #[serde(default)]
        #[ts(optional = nullable)]
        configuration: Option<String>,
    },
    /// モード表のセルを一括で書く（GUI の表の編集）。
    SetModeStates {
        cells: Vec<ModeCell>,
    },
    // ---- ネット
    CreateNet {
        net: Net,
    },
    /// ネットの性質を丸ごと置き換える（`net.id` が対象）。
    #[serde(alias = "update_net")]
    ReplaceNet {
        net: Net,
    },
    /// ネットのフィールドを 1 つ書く（ほかの行は触らない）。`ReplaceNet` は丸ごとの置き換え。
    SetNetField {
        net: String,
        field: NetField,
    },
    /// ネットを消す（部品のポートとハーネスからも外す）。
    RemoveNet {
        id: String,
    },
    // ---- 解析ケース・出典・ハーネス・マヌーバ（無ければ作り、あれば変わった行だけを書き換える）
    /// 解析ケースを書く（`case.id` が対象）。
    SetCase {
        case: Case,
    },
    RemoveCase {
        id: String,
    },
    /// 出典を書く（`source.id` が対象）。値から参照されている出典は消せない（検証で拒む）。
    /// `dir`（`sources/` からの相対。`a/b`。省けば直下。読み方は `fune_store::layout::parse_subdir`）は新しい出典の置き場所
    /// で、既にある出典は今のファイルに書く（今と違う `dir` は拒む。移すのは `MoveSource`）。
    SetSource {
        source: Source,
        #[serde(default)]
        #[ts(optional = nullable)]
        dir: Option<String>,
    },
    RemoveSource {
        id: String,
    },
    /// 出典を別のディレクトリへ移す（`dir` は `sources/` からの相対。`.` なら直下）。ID・参照は変わらない。
    MoveSource {
        id: String,
        dir: String,
    },
    /// 地上局を足す（`conditions/ground/<id>.toml`。同じ ID があれば拒む）。帯域ごとの性能（`[link.<帯域>]`）は `SetSetting` で書く。
    /// 緯度・経度・高度・最低仰角は角度・長さの量（次元は検査が見る）。
    CreateGroundStation {
        id: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        latitude: Option<fune_model::value::Quantity>,
        #[serde(default)]
        longitude: Option<fune_model::value::Quantity>,
        #[serde(default)]
        altitude: Option<fune_model::value::Quantity>,
        #[serde(default)]
        min_elevation: Option<fune_model::value::Quantity>,
    },
    /// 地上局を消す（通信の解析の `stations` に挙げられていれば拒む）。
    RemoveGroundStation {
        id: String,
    },
    /// 地上局の名前を変える（通信の解析の `stations` も書き換える）。
    RenameGroundStation {
        id: String,
        to: String,
    },
    /// ハーネス区間を書く（`harness.id` が対象）。
    SetHarness {
        harness: Harness,
    },
    RemoveHarness {
        id: String,
    },
    /// マヌーバを足す（`maneuver.id` が対象。同じ ID があれば拒む）。
    CreateManeuver {
        maneuver: Maneuver,
    },
    /// マヌーバを書く（`maneuver.id` が対象。無ければ作り、あれば変わった行だけを書き換える）。
    SetManeuver {
        maneuver: Maneuver,
    },
    /// マヌーバを消す（ほかのマヌーバの `after` が指していれば、消したマヌーバの `after` につなぎ直す）。
    RemoveManeuver {
        id: String,
    },
    /// フェーズを足す（`phase.id` が対象。同じ ID があれば拒む。`orbit`・`law` も書かれていれば書く）。
    CreatePhase {
        phase: Phase,
    },
    /// フェーズを書く（`phase.id` が対象。無ければ作り、あれば見出しの欄を置き換える。`orbit` が無い・`law` が空なら、今の
    /// `[orbit]`・`[law.*]` は残す。それらの値は `SetPhaseField` で書く）。
    SetPhase {
        phase: Phase,
    },
    /// フェーズを消す（ケースの `phase` が指していれば、適用後の検査が拒む）。
    RemovePhase {
        id: String,
    },
    /// フェーズの名前を変える（ケースの `phase` も書き換える）。
    RenamePhase {
        id: String,
        to: String,
    },
    /// フェーズのファイルの中の軌道（`orbit.altitude`）か姿勢則（`law.NOMINAL.law`）の値を 1 つ書く（None なら消す）。
    /// `path` はファイルの中のキーの列で、先頭は `orbit` か `law`（それ以外の欄は `SetPhase`）。
    SetPhaseField {
        phase: String,
        path: String,
        #[serde(default)]
        value: Option<SettingValue>,
    },
    /// 設計の軌道（`conditions/orbit.toml`）の今の値を、フェーズの `[orbit]` へ丸ごと写す（フェーズの軌道があれば置き換える。
    /// 上書きの出発点で、1 手で済む。設計に軌道が無ければ拒む）。
    CopyPhaseOrbit {
        phase: String,
    },
    /// フェーズの軌道の上書き（`[orbit]`）を丸ごと消す（設計の軌道に戻る）。
    UnsetPhaseOrbit {
        phase: String,
    },
    /// フェーズのモードの姿勢則の上書き（`[law.<モード>]`）を丸ごと消す（設計の姿勢則に戻る）。`mode` が無ければ
    /// すべてのモードの上書きを消す（上書きが 1 つも無くても通る。姿勢則を丸ごと置き換える編集の前置き）。
    UnsetPhaseLaw {
        phase: String,
        #[serde(default)]
        #[ts(optional = nullable)]
        mode: Option<String>,
    },
    /// 解析ケースのフェーズを書く（None なら外す。ケースのほかの欄は変えない）。
    SetCasePhase {
        case: String,
        #[serde(default)]
        phase: Option<String>,
    },
    /// 解析ケースの時刻（`epoch`）を書く（None なら外す。ケースのほかの欄は変えない。時刻の読み方の検査は service が持つ）。
    SetCaseEpoch {
        case: String,
        #[serde(default)]
        epoch: Option<String>,
    },
    /// 名前のついたレコード（解析ケース・マヌーバ・要求・ハーネス・出典・フェーズの見出し）の欄を 1 つだけ書く
    /// （`value` が None ならその欄を外す。ほかの欄は変えない。レコードが無ければ拒む）。`SetCase`・`SetManeuver` などが
    /// 丸ごと置き換えるのに対し、これは書いた欄だけを変える: `fune set <集まり>.<ID>.<欄> <値>`。
    /// `field` は `RecordKind::fields` の名前（入れ子の表は `constraint.value`）。値の型は欄の宣言が決め、service が読む。
    /// ケースのフェーズと時刻の欄は専用の Op（`SetCasePhase`・`SetCaseEpoch`）。
    SetRecordField {
        record: RecordKind,
        id: String,
        field: String,
        #[serde(default)]
        value: Option<RecordValue>,
    },
    /// 形態を足す（同じ ID があれば拒む）。
    CreateConfiguration {
        id: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        label_en: Option<String>,
        #[serde(default)]
        description: Option<String>,
    },
    /// 形態の見出し（`label`・`label_en`・`description`）を書く（無ければ作る）。部品ごとの姿勢（`[pose.*]`）は今のまま残す。
    SetConfiguration {
        id: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        label_en: Option<String>,
        #[serde(default)]
        description: Option<String>,
    },
    /// 形態を消す（ファイルごと。形態を指す参照元は今は無い）。
    RemoveConfiguration {
        id: String,
    },
    /// 形態の名前を変える（ファイルを移す。形態を指す参照が増えたら、その書き換えも同じ索引で行う）。
    RenameConfiguration {
        id: String,
        to: String,
    },
    /// 形態での部品の姿勢の上書きを消す（基準の姿勢に戻る。空になった `[pose]` の表は消え、見出しは残る。上書きが無ければ拒む）。
    UnsetConfigurationPose {
        configuration: String,
        part: String,
    },
    /// 要求を足す（`requirement.id` が対象。同じ ID があれば拒む）。
    CreateRequirement {
        requirement: Requirement,
    },
    /// 要求を書く（`requirement.id` が対象。無ければ作り、あれば丸ごと置き換える）。
    SetRequirement {
        requirement: Requirement,
    },
    /// 要求を消す。
    RemoveRequirement {
        id: String,
    },
    // ---- 状態の表
    /// 外のファイルから読んだ状態の表を書く（`tables/<ID>.toml` と `tables/<ID>.csv`。`table.id` が対象）。`replace` でなければ、
    /// 同じ ID があれば拒む。`data` は CSV の本文（換算は service の `edit::table_import_op` が済ませる）。
    ImportTable {
        table: DataTable,
        data: String,
        /// 読んだファイルのパス（コマンドの表示用。Op はこのファイルを読まない）
        file: String,
        /// 読んだ区間の番号（1 から。区間が 1 つなら書かない）
        #[serde(default)]
        segment: Option<u32>,
        #[serde(default)]
        replace: bool,
    },
    // ---- 名前の変更・通信の回線・プロジェクト・ローカルのカタログ（手書きでしか直せなかったもの。#330）
    /// ネットの名前を変える（部品のポートの `net`・ハーネスの `nets`・図のノードのキーも書き換える）。
    RenameNet {
        id: String,
        to: String,
    },
    /// ハーネス区間の名前を変える（ほかのエンティティはハーネスの ID を持たないので、ファイルの移動だけ）。
    RenameHarness {
        id: String,
        to: String,
    },
    /// 解析ケースの名前を変える（`analysis.common.default_case`・要求の `quantify.cases` も書き換える）。
    RenameCase {
        id: String,
        to: String,
    },
    /// 出典の名前を変える（部品とカタログ品の値の出典・カタログ品の `source` / `datasheet`・要求の `source` も書き換える）。
    /// 共有カタログの出典と、共有カタログの品が使っている出典は、読み取り専用なので拒む。
    RenameSource {
        id: String,
        to: String,
    },
    /// マヌーバの名前を変える（ほかのマヌーバの `after` も書き換える）。
    RenameManeuver {
        id: String,
        to: String,
    },
    /// 通信の回線を足す（`analysis/comm.toml` の `[link.<id>]`。読み込める最小の 3 つ。ほかの値は `SetSetting` で書く）。
    /// 同じ名前があれば拒む。部品・帯域の実在は最後の検査が見る。
    CreateCommLink {
        id: String,
        direction: LinkDirection,
        part: String,
        band: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        data_rate: Option<Quantity>,
    },
    /// 通信の回線を消す（`data_downlink` がその回線なら外す。要求の判定のキーが名指していれば拒む）。
    RemoveCommLink {
        id: String,
    },
    /// 通信の回線の名前を変える（`data_downlink`・要求の判定のキー `margin:<回線>@<局>` / `pfd:<回線>@<局>` も書き換える）。
    RenameCommLink {
        id: String,
        to: String,
    },
    /// `fune.toml` の `[project]` のフィールドを書く（`name`・`label`）。
    SetProjectField {
        field: ProjectField,
    },
    /// このプロジェクトの中のカタログ（`[[catalog]] name = … path = …`）を足す。置き場所は `path`（プロジェクトの中の相対パス）。
    /// 名前は ID の規則に従い、既にあるカタログと重ならないこと。ディレクトリは作らない（品を足すとき作られる）。
    #[serde(alias = "add_local_catalog")]
    CreateLocalCatalog {
        name: String,
        path: String,
    },
    // ---- 図の配置（見た目だけ）
    /// 図の配置を一括で書く（`view/<view>.toml`。挙げたノードだけを書き換え、`remove` は消す）。
    SetViewLayout {
        view: String,
        #[serde(default)]
        nodes: Vec<ViewNodePos>,
        #[serde(default)]
        remove: Vec<String>,
    },
    /// 線の経路と表示上の端点側を書く。
    SetViewEdge {
        view: String,
        key: String,
        edge: fune_model::design::ViewEdge,
    },
    /// 線を自動経路に戻す。
    UnsetViewEdge {
        view: String,
        key: String,
    },
    /// 図の全ノード位置・経路をリセットする。
    ResetView {
        view: String,
    },
    // ---- 設定
    /// `conditions/`・`analysis/`・`budget/` の値（`path` は `analysis.power.dod_max` の形。None なら消す）。
    SetSetting {
        path: String,
        #[serde(default)]
        value: Option<SettingValue>,
    },
}
