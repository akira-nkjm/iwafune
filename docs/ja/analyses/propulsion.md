# 推進解析

推進解析は概念設計で次の問いに答えます。ミッションにはどれだけの速度増分（ΔV）が要るか、遷移にはいくらかかりどの日付で行うか、推薬をどれだけ積みタンクに収まるか、推薬を使うにつれてスラスタの使用量、軌道、質量特性がどう変わるかです。

| ID | 目的 | 主な入力 | 主な出力 |
|---|---|---|---|
| `propulsion.dv_budget` | 区分ごとに ΔV を足し、マージンを掛ける | マヌーバ、直接書いた余裕、リアクション制御のアンロード | 公称と、マージン込みの ΔV |
| `propulsion.maneuvers` | 噴射と遷移を 1 つずつ計算する | 初期軌道、目標軌道、日付、スラスタ | 噴射、遷移時間、噴射時間、推薬 |
| `propulsion.transfer_check` | 日付つきの惑星間巡航を伝播し直す（地球 ⇄ 月は対象外） | 日付つきの遷移 | 到着のずれ、最接近、速度の差 |
| `propulsion.launch_window` | 出発と到着の日付を探索する | 天体の組、フライバイ、探索の設定 | 日付の格子、最小の点 |
| `propulsion.orbit_history` | マヌーバの順に軌道をたどる | 初期軌道、マヌーバ | 日付つきの軌道区間と質量 |
| `propulsion.propellant` | 推薬とタンクの大きさを決める。書いた搭載量があれば、それを使い減らす | マヌーバ、マージン、タンク、書いた搭載量 | 積載量、タンクとマヌーバごとの使用量と残量、残留、容積の余裕 |
| `propulsion.thruster_usage` | 使用量をスラスタの定格と比べる | 設計の噴射、定格 | インパルス、噴射時間、噴射回数 |
| `propulsion.mass_properties` | 推薬を質量特性に加える | 部品、タンクの位置、積載量 | 寿命初期と寿命末期の質量、重心、慣性 |

噴射中に使える電力は [`power.thrust_balance`](power.md) で解析します。ここでは繰り返しません。

## 共通の前提

### すべての解析に共通する入力

- 最初の軌道は設計の軌道（`conditions/orbit.toml`）で、ケプラー要素に直して使います。時刻、慣性軸、伝播法は[軌道の共通の前提](orbit.md)にあります。
- マヌーバは `maneuvers/` のファイルです。順序は `Design::ordered_maneuvers` で決まり、`after` のないマヌーバが ID 順に先頭に並び、続くマヌーバは `after` でつなぎます。マヌーバの出発天体は、この順で前のマヌーバが替えた中心天体で、`after` でつながっているかは問いません。データモデルは[設計モデル §7.7](../../model.md)にあります。
- 乾燥質量は `analysis.propulsion.dry_mass` です。設定がなければ部品の質量特性の総質量を使います。`propulsion.mass_properties` は常に部品の項目を使います。
- スラスタは役割 `propulsion_thruster` の部品と、マヌーバが `thruster` で指す部品で、`thrust`（N）と `isp`（s）が必須です。タンクは役割 `propellant_tank` の部品で、`tank_volume` が必須、`propellant_mass`（搭載量）は任意です。任意の値（スラスタの定格、`min_impulse_bit`、`power`、タンクの `propellant_mass`、`propellant_density`）が書かれているのに読めないときは、値がないことにせず、部品を名指しした入力不足にします。負の `rated_firings` も同じです。このページの解析のうち、定格と `min_impulse_bit` を読むのは `propulsion.thruster_usage` だけ、`power` を読むのは `propulsion.maneuvers` だけなので、ほかの解析は止まりません。
- `thruster` のないマヌーバは ΔV だけを求めます（注記 `no_thruster`）。
- 設定は `analysis.propulsion.dry_mass`、`dv_margin`（既定 0.10）、`residual_fraction`（既定 0.03）、`[launch_window]` の表です。既定値は projection ではなく `crates/lib/analysis/src/propulsion/input.rs` に置いてあります。

### ロケット方程式と推薬流量の置き場所

スラスタは有効排気速度 $v_\mathrm e$ で推薬を噴き出します。質量が $m_0$ から $m_1$ に減る機体に運動量保存を当てると、ツィオルコフスキーの式が得られます（Curtis 第 11 章、Vallado 第 6 章）。

```math
v_\mathrm e = g_0 I_\mathrm{sp},\quad
\Delta v = v_\mathrm e \ln\frac{m_0}{m_1},\quad
m_\mathrm p = m_0\left(1-e^{-\Delta v/v_\mathrm e}\right),\quad
\dot m_\mathrm p = \frac{F}{v_\mathrm e},\quad
t_\mathrm b = \frac{m_\mathrm p}{\dot m_\mathrm p}.
\tag{1}
```

| 記号 | 意味 | 単位 |
|---|---|---|
| $g_0$ | 標準重力加速度 9.80665 | m/s² |
| $I_\mathrm{sp}$ | 比推力 | s |
| $v_\mathrm e$ | 有効排気速度 | m/s |
| $m_0,m_1,m_\mathrm p$ | 噴射前の質量、噴射後の質量、使った推薬 | kg |
| $F$ | 推力 | N |
| $\dot m_\mathrm p$ | 推薬の質量流量（正） | kg/s |
| $t_\mathrm b$ | 噴射時間 | s |

式 (1) は [`crates/lib/astro/src/rocket.rs`](../../../crates/lib/astro/src/rocket.rs) に 1 回だけ書いてあります（`G0` は `sat_astro::constants::G0`）。推薬の質量流量 $F/(I_\mathrm{sp}g_0)$ をここだけに置くことは `cargo xtask check` が検査します。列の計算、[姿勢系](aocs.md)のアンロード推薬の見積もり、推力つきの数値伝播はどれもこの関数を呼びます。

### マヌーバの列と 2 つのマージン

`propulsion.launch_window` 以外の解析は同じ列の計算（`sequence.rs`）を使います。launch_window は計画の関数を直接呼びます。列の計算はマヌーバを順に当て、噴射のたびに質量を減らします。モードは 2 つあります。

| モード | ΔV の倍率 $s$ | 残留割合 $f_\mathrm r$ | 使う解析 |
|---|---|---|---|
| 公称 | 1 | 0 | `propulsion.maneuvers`、`propulsion.dv_budget`、`propulsion.orbit_history`、`propulsion.transfer_check` |
| 設計 | $1+f_\mathrm{dv}$ | `residual_fraction` | `propulsion.propellant`、`propulsion.thruster_usage`、`propulsion.mass_properties`（`propulsion.propellant` 経由） |

設計モードでは、ΔV が $\Delta v_i$ の噴射ごとに $m_\mathrm p = m(1-e^{-s\Delta v_i/v_\mathrm e})$ を使います。ΔV のマージン $f_\mathrm{dv}$ は噴射 1 回ごとに掛かり、フライバイの噴射と直接書いた余裕も対象です。有限噴射の損失の見積もりは倍率を掛ける前の ΔV で行います。`propulsion.dv_budget` ではマージンが合計に掛かり、計算したアンロードの ΔV も含みます。推薬の解析はアンロードの推薬を別に足します。

列がどの搭載量から始まるかは 1 か所（`load.rs`。`sequence.rs` が使います）で決めます。**搭載量を書かないとき**（どのタンクにも `propellant_mass` がない）、初期質量は入力ではなく、列が必要とする量を逆算して積みます（下記）。**搭載量を書くとき**（どれかのタンクに `propellant_mass` がある）、初期質量は乾燥質量に書いた搭載量の合計を足した値 $m_0=m_\mathrm d+\sum m_{\mathrm{load},k}$ で、公称の列も設計の列も同じ質量から始まります。各マヌーバはその質量から式 (1) で推薬を引き、残留割合は初期質量を決めません（残った推薬を使えない分と余りに分けるだけです。`propulsion.propellant` を参照）。`propellant_mass` のないタンクは、この合計では空として数え、そのタンクに推薬が要るときは `propulsion.propellant` が違反にします（空にするタンクには `0 kg` を書きます）。列を読む解析（`propulsion.maneuvers`、`propulsion.dv_budget`、`propulsion.orbit_history`、`propulsion.thruster_usage`、質量バジェットと打ち上げ機の確認が使うウェット質量）は、どれも同じ搭載量を見ます。

搭載量を書かないときは、列の最後に残る質量が乾燥質量に残留推薬を足した値になるまで $m_0$ を繰り返し更新します。残留推薬は使った推薬の $f_\mathrm r$ 倍です（収束しなければ「The propellant mass does not converge」の誤りにします）。数値伝播のマヌーバが仮の質量で推薬を使い切ったとき（入力の誤りではなく、仮の質量が低いだけ）は、仮の質量を 2 倍にして繰り返しをやり直します。

```math
m_\mathrm{end}=m_\mathrm d+f_\mathrm r\,(m_0-m_\mathrm{end})
\;\Rightarrow\;
m_\mathrm{end}=\frac{m_\mathrm d+f_\mathrm r m_0}{1+f_\mathrm r}.
\tag{2}
```

数値伝播（`propagated`）のマヌーバは、列のその時点の軌道・時刻・質量から始まります。Edelbaum の見積もりで積分時間の上限を決めます。そのマヌーバには積分で得た ΔV と所要時間を使い、目標に届かなかった場合も、終了軌道で後続の目標の省略した要素を補います。推薬の搭載量を省略したときは、初期質量を反復するたびに列を計算します。推薬バジェットでは伝播した ΔV に式 (1) を使います。スラスタの使用量の解析では、公称の列で積分した噴射時間と推薬を使います。解析の質量の反復で比による更新が上限に達した場合は、割線法の更新を試します。

数値伝播は、Edelbaum の操舵のため、傾斜角の変化が 2 ラジアン（約 114.6°）以下であることを求めます。傾斜角が停止条件に選ばれる（傾斜角の変化が長半径の変化より支配的な）0° か 180° の面変更では、各制御刻みで軌道法線が掃く角度で到達を決め、到達した刻みの中で赤道に最も近づく補間した時点で終わります。長半径の変化が支配的なときは長半径が停止条件になり、この補間は行いません。制御の刻みの途中で軌道が楕円を外れて長半径の目標を越えるときは、その刻みを二分法で按分して到達とします。返す状態の値が目標の相対 $10^{-6}$ 以内でなければ、到達とせず誤り（`The orbit became non-elliptic before the target was reached`）にします。経過時刻の足し算の丸めだけの、上限までの残りは積分しません。

## propulsion.dv_budget ΔV バジェット

### 何に答えるか

ミッションに必要な ΔV を、目的の区分（軌道投入、軌道維持、アンロード、廃棄、その他）ごとに求めます。マージンと、スラスタでリアクションホイールをアンロードするときの推定コストも含みます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| マヌーバの列 | 区間ごとのアンロード ΔV (3) | 区分ごとの ΔV | `unloading_direction` |
| マージン | 合計とマージン (4) | 合計 $\Delta v_\mathrm{total}$ | `unloading_note` |
| アンロードの区間、RCS のスラスタ | | マージン込みの合計 $\Delta v_\mathrm{design}$ | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| マヌーバ（公称の列） | $\Delta v_i$ | m/s | `maneuvers/` の `category`、`method`、目標または `delta_v` | 1 つ以上 |
| マージン | $f_\mathrm{dv}$ | 1 | `analysis.propulsion.dv_margin` | 0.10 |
| アンロードの区間 | $T_j$ | s | フェーズの `duration`、なければミッション期間 | 任意 |
| アンロードの環境、RCS のスラスタ | | | [RW アンロード](aocs.md)と同じ。スラスタは役割 `thruster` の部品 | 任意 |

### 式

直接書いた `delta_v` は余裕です。軌道は変えず、その `category` にそのまま数えます。スラスタによる RW のアンロードは ΔV 換算で、RW の運動量を捨てるために燃やす推薬を式 (1) で ΔV に直したものです。並進の指令ではありません。

```mermaid
flowchart LR
    A[Nominal maneuver sequence] --> E[Group by category]
    D[RCS unloading per leg] --> E
    E --> F[Sum]
    F --> G[Apply margin]
```

*計算したアンロード分は区分 `unloading` に書いた余裕へ加算します。*

**区間ごとのアンロード。** 区間は、期間のあるフェーズがあればフェーズの順で（期間のないフェーズは、アンロードの入力を作れるときは区間として一覧に載せますが数えません。作れないときに限って、寄与が 0 なので区間にせず、ほかの区間を止めません。未定義の形態を参照するフェーズも同じです。期間のあるフェーズに同じ不足があれば、アンロード全体が `unloading_inputs_missing` になります）、なければ設計の軌道とミッション期間の 1 区間です。区間ごとに `aocs.rw_unloading` で機体の正負の軸方向と対角方向をサンプルにします。RCS がすべてのサンプルでアンロードできるなら、最も推薬を必要とする方向が 1 日あたりの ΔV $u_j$（m/s 毎日）を決めます。$\mathbf H_\mathrm{sec}$ は周期 $P$ の 1 周回に溜まる永年の角運動量、$T_\mathrm{day}=86400$ s とします。

```math
H_\mathrm{day}=\frac{\lVert\mathbf H_\mathrm{sec}\rVert\,T_\mathrm{day}}{P},\qquad
u_j=v_\mathrm{e,eff}\ln\frac{m_\mathrm{sc}}{m_\mathrm{sc}-m_\mathrm{day}},\qquad
v_\mathrm{e,eff}=\frac{\sum_i F_i}{\sum_i F_i/v_{\mathrm e,i}} .
\tag{3}
```

$H_\mathrm{day}$ は 1 日に捨てる運動量（N·m·s）です。$m_\mathrm{day}$ は同時に噴射するスラスタが 1 日に使う推薬（kg）で、[姿勢系のアンロード時間](aocs.md)と同じ方法で求めます。$m_\mathrm{sc}$ は姿勢系の入力にある機体の質量で、和は噴射するスラスタについて取ります。

**合計。** 行は区分ごとにまとめ（軌道投入、軌道維持、アンロード、廃棄、その他）、合計に対する割合も付けます。期間のない区間は一覧に載せますが数えません。アンロードできない方向のサンプルがある区間も数えず、警告を出します。1 日分のアンロードに 1 日を超える噴射が必要でも、バジェットには ΔV の見積もりを含めます。噴射時間の違反は `aocs.rw_unloading` に出ます。1 日分の推進剤が機体質量以上の区間は集計から外し、ΔV に換算できないことを `unloading_delta_v` で警告します。

```math
\Delta v_\mathrm{total}=\sum_i\Delta v_i+\sum_j u_j\frac{T_j}{T_\mathrm{day}},\qquad
\Delta v_\mathrm{design}=(1+f_\mathrm{dv})\,\Delta v_\mathrm{total}.
\tag{4}
```

各 $\Delta v_i$ はマヌーバの公称値で、`finite_burn` のマヌーバでは有限噴射の損失を含みます。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `rows[]` | m/s、1 | 区分、ΔV、合計に対する割合、マヌーバ ID、RCS アンロードを含むか |
| `total`、`margin`、`margin_delta_v`、`total_with_margin` | m/s、1 | 合計、マージン、マージン分、マージン込みの合計 |
| `unloading` | 各種 | 区間ごとの運動量、最悪の方向、推薬、ΔV |
| `dated_transfers`、`checks` | 各種 | 日付つきの遷移の結果と警告 |

### 検査と判定

総量の上限はないので、合格や違反の判定はありません。`propulsion.maneuvers` と同じ、日付つきの遷移とフライバイの警告に加えて、次が付くことがあります。

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `unloading_direction` | — | — | 区間で最悪の方向に捨てられない |

`unloading_note` は、アンロードを足さなかった理由です。`no_rcs`（`thruster` の部品がない）、`unloading_inputs_missing`、`no_mission_duration`、`not_unloadable`（どの区間も捨てられない）があります。

### 計算例

デモ（`fixtures/demo-6u`）には `RAISE`（軌道投入）と `DEORBIT`（廃棄）があり、アンロード用の `thruster` の部品はありません（`unloading_note = "no_rcs"`）。プログラムは 27.22332863 m/s と 97.84039482 m/s を出力します。

| 量 | 式 | 値 |
|---|---|---|
| $\Delta v_\mathrm{total}$ | (4) | $27.22332863+97.84039482=125.06372345$ m/s |
| $\Delta v_\mathrm{design}$ | (4) | $1.10\times125.06372345=137.57009579$ m/s |
| 割合 | | 21.77 % と 78.23 % |

プログラムは `total_with_margin` を 137.570096 m/s と出力します。

### 限界

- アンロードの推定は外乱の環境を区間ごとに 1 回、一定の姿勢系の機体質量で評価し、区間の長さで拡大します。
- 直接書いたアンロードの余裕と、計算したアンロードの ΔV は、同じ行に両方数えます。
- 推力の不釣り合いによる並進は ΔV に含めません。

### 検証とソース

`propulsion/tests.rs::dv_budget_sums_by_category_with_the_default_margin` が区分ごとの合計と既定のマージンを確かめ、`propulsion/unloading_tests.rs::hundred_days_of_a_micro_newton_metre_by_hand` が一定のトルクが 100 日続いたときのアンロードを手計算で導きます。ソースは [dv_budget.rs](../../../crates/lib/analysis/src/propulsion/dv_budget.rs) と [unloading.rs](../../../crates/lib/analysis/src/propulsion/unloading.rs) です。

## propulsion.maneuvers マヌーバ

### 何に答えるか

マヌーバごとに、ΔV、経過時間、噴射時間、推薬、前後の軌道を順に求めます。マージンも残留推薬も含まない公称の列です。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 初期軌道と目標軌道 | 速さと噴射 (5) | ΔV $\Delta v$、`ideal_delta_v` | `dated_transfer_plane` |
| 方式、スラスタ | 低推力 (6)、天体間の渦巻き (6a)、有限噴射 (7) | 遷移時間、噴射時間 | `dated_transfer_timing` |
| 遷移の日付、フライバイ | Lambert の弧、脱出と捕獲 (8)、月の遷移の親のまわりの円錐曲線 (8a) | $C_3$、$v_\infty$、赤緯 | `swing_by_turn`、`swing_by_unpowered` |
| 推力つき飛行の制約 | フライバイ (9) | 推薬、質量 | `finite_burn_arc` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 初期軌道 | | | 設計の軌道（ケプラー要素） | 必須 |
| 目標軌道、天体 | $r_\mathrm p,r_\mathrm a,i$ | m、m、rad | `target.altitude`、`perigee_altitude`、`apogee_altitude`、`inclination`、`target.body` | 書かない要素は前のまま |
| 方式 | | | `method`: `impulsive`、`finite_burn`、`low_thrust`、`propagated` | 必須 |
| 中間の遠地点、直接書いた余裕 | $r_\mathrm b,\Delta v$ | m、m/s | `via_altitude`、`delta_v`（目標、`via_altitude`、`transfer` とは併用不可） | 任意 |
| スラスタ | $F,I_\mathrm{sp}$ | N、s | `thruster`、`thrust`、`isp` | `propagated` では必須 |
| 推力つき飛行の制約 | | | `[constraints]`: `sunlit_only`、`duty`、`steering`（`propagated` のみ）、`mode` | off、1、tangential |
| 遷移の日付 | | | `transfer.departure`、`arrival`、`departure_by`（兄弟の天体の間、または天体とその子の天体の間） | 日付なしならホーマン。`spacecraft` |
| フライバイ | $h_\mathrm{min}$ | m | `[[transfer.flybys]]` の `body`、`date`、`min_altitude`、`powered` | `powered = true`。水星 200 km、金星・地球・火星 300 km。巨大惑星には既定がない |

`propagated` 以外では制約を無視します（`ignored_constraints`）。

### 式

軌道は近地点半径、遠地点半径、傾斜角で持ち、近点線は揃っていて、噴射はすべて近点か遠点での接線方向です。各マヌーバは前の軌道から始め、噴射は順に式 (1) で推薬になります。直接書いた `delta_v` は軌道の計算を省きます。

**インパルス。** 近点・遠点の間で接線方向の 2 回噴射を行い、安い方の順序を選びます。ビスビバ方程式（vis-viva）の速さ $v(r,a)$ に対し、速さを $v_1\to v_2$ に変え、速度の向きを $\theta$ 回す噴射の ΔV は、余弦定理で求めます。

```math
v(r,a)=\sqrt{\mu\left(\frac2r-\frac1a\right)},\qquad
\Delta v=\sqrt{v_1^2+v_2^2-2v_1v_2\cos\theta}.
\tag{5}
```

面の角度 $\theta=|\Delta i|$ は半径の大きい側の噴射に合わせます。公称のホーマンの遷移時間は遷移楕円の周期の半分で、`via_altitude` を書くとバイエリプティック遷移になります。どちらも、報告する巡航時間は残した噴射が及ぶ時間範囲で、無視できる端の噴射があれば、それに隣る区間は除きます。

![遠点・近点間の遷移と接線噴射](../../assets/figures/propulsion-transfer.svg)

*遷移楕円は 2 つの近点・遠点の半径を結び、両端で接線方向に噴射します。*

**低推力**（Edelbaum 1961）。半径 $a_0,a_1$ の円軌道どうしのらせんで、$v_0=\sqrt{\mu/a_0}$、$v_1=\sqrt{\mu/a_1}$ とします。時間は噴射時間です。離心率が $10^{-3}$ を超えると、注記 `low_thrust_circular_approximation` が付きます。

```math
\Delta v_\mathrm{low}=\sqrt{v_0^2+v_1^2-2v_0v_1\cos\left(\tfrac\pi2\Delta i\right)} .
\tag{6}
```

**天体間の低推力**（日付なしの `target.body` と `method = "low_thrust"`）。それぞれの中心天体のまわりの 3 つの連続噴射（渦巻き）を順につなぎます。推力は一定で、太陽からの距離では変えません。(i) 出発の天体のまわりで、現在の軌道 $a_0$ から脱出します。これは (6) の $a_1\to\infty$、つまり $v_1\to0$・$\Delta i=0$ の極限で、円軌道の速さになります。(ii) 共通の親のまわりで、2 つの天体の軌道半径 $r_1,r_2$（ホーマンの見積もりと同じ半径）の間を Edelbaum の式 (6) で渡ります。$\Delta i$ は 2 つの軌道面の法線のなす角で、法線は Standish の表の J2000 の平均の傾斜角と昇交点から決めます（地球は約 0°、火星は 1.85°）。(iii) 到着の天体のまわりで、目標の軌道 $a_2$ へ捕獲されます（(i) と同じ極限）。注記は `low_thrust_spiral`（常に）、`low_thrust_circular_approximation`（離心軌道。長半径の円で置き換えます）、`via_altitude_ignored` です。区間ごとに式 (1) で推薬を順に引き、遷移時間は噴射時間の合計です。マヌーバのあとの軌道は、到着の天体のまわりの目標の軌道です。

```math
\Delta v_\mathrm{esc}=\sqrt{\mu_1/a_0},\qquad
\Delta v_\mathrm{helio}=\sqrt{v_{r_1}^2+v_{r_2}^2-2v_{r_1}v_{r_2}\cos\left(\tfrac\pi2\Delta i\right)},\qquad
\Delta v_\mathrm{cap}=\sqrt{\mu_2/a_2}.
\tag{6a}
```

**有限噴射**（Robbins 1966）。向きを固定した噴射が弧 $\phi=nt_\mathrm b$（$n=\sqrt{\mu/r^3}$ は噴射半径での値）を掃くので、推力のうち速度方向の成分だけが役に立ちます。$\phi>\pi$ のとき、または繰り返しが収束しないときは、理想の ΔV を使います。

```math
\Delta v_\mathrm{finite}=\Delta v_\mathrm{ideal}\,\kappa(\phi),\qquad
\kappa=\begin{cases}1+(\phi/2)^2/6,&|\phi/2|<10^{-6}\\[2pt](\phi/2)/\sin(\phi/2),&\text{otherwise.}\end{cases}
\tag{7}
```

**数値伝播。** 状態と ΔV を、最初の軌道の力モデルで、見積もり（式 6）から積分します。`steering` は `tangential`（速度の向き。傾斜角も変えるときは面の外へ偏揺れさせます）か `inertial` です。`duty` $d$ は噴射した時間を噴射してよい時間の $d$ 倍までにし、`sunlit_only` は日照中だけ噴射します。停止は 1 つの観測量が目標を横切ったとき（$|v_0-v_1|\ge\tfrac\pi2 v_0|\Delta i|$ なら平均の長半径、そうでなければ接触傾斜角）か、時間の上限です（最後の制御の刻みは上限で切ります。`propagation_not_reached`）。Edelbaum の見積もりでは、出発と到着の軌道を長半径が同じ円軌道として扱います。伝播が目標への到達を判定する量は長半径か傾斜角です。時間の上限が 2,000,000 制御ステップを超える入力は拒否します。

**天体間の遷移とフライバイ。** `target.body` が中心天体と違えば、軌道は円で同一平面とみなします（兄弟の天体の間は太陽のまわり、親子の間は親のまわりのホーマン）。傾斜角の変更は無視し（`plane_change_ignored`）、対応するのは `impulsive` と `finite_burn` です（日付なしで兄弟の天体の間の `low_thrust` は渦巻きの見積もり (6a) です。`propagated`、日付つきの `low_thrust`、親子の組の `low_thrust` はエラーです）。`transfer` を書くと、各弧は `departure` の出発天体と `arrival` の目標天体の間の Lambert の問題です（DE440 または解析式の暦。`ephemeris` を参照）。周回数 0 の順行の解（普遍変数。Curtis アルゴリズム 5.2、Vallado アルゴリズム 58。[lambert.rs](../../../crates/lib/astro/src/transfer/lambert.rs) を参照）が弧の速度 $\mathbf v_1,\mathbf v_2$ を与えます。超過速度は $\mathbf v_{\infty,\mathrm{dep}}=\mathbf v_1-\mathbf v_\mathrm{body,dep}$、$\mathbf v_{\infty,\mathrm{arr}}=\mathbf v_2-\mathbf v_\mathrm{body,arr}$ で、パーキング軌道または捕獲軌道の近点半径 $r_\mathrm p$（長半径 $a_\mathrm{orbit}$、$\mu$ はその天体のもの）での噴射の費用は次のとおりです。

```math
C_3=\lVert\mathbf v_{\infty,\mathrm{dep}}\rVert^2,\qquad
v_\mathrm p=\sqrt{v_\infty^2+\frac{2\mu}{r_\mathrm p}},\qquad
\Delta v_\mathrm{esc/cap}=\left|v_\mathrm p-v(r_\mathrm p,a_\mathrm{orbit})\right|.
\tag{8}
```

**天体とその子の天体の間（地球 → 月、月 → 地球）。** 遷移の軌道は、パーキング軌道（または到着の軌道）の近点から始まる（または終わる）親のまわりの 1 本の円錐曲線で、2 つの天体の間の Lambert の弧ではありません。月の状態 $\mathbf r_\mathrm M,\mathbf v_\mathrm M$ を、到着の日（親 → 子）か出発の日（子 → 親）の暦から取り、$R=\lVert\mathbf r_\mathrm M\rVert$、親側の軌道の近点の半径を $q$、飛行時間を $T$ とします。円錐曲線は近点の半径が $q$ で、ちょうど $T$ で半径 $R$ に届きます。未知数は離心率 $e$ ひとつで、Kepler の時間の式を、区間を挟んだ二分法で解きます（楕円、放物線は Barker の式、双曲線）。遷移の面は月の軌道面（$\mathbf r_\mathrm M$ と $\mathbf v_\mathrm M$ を含む面）で順行、パーキング軌道もこの面にあるとみなします（同一面の出発。面の変更の噴射は足しません）。

```math
T=\frac{E-e\sin E}{n}\ (e<1),\quad T=\frac{e\sinh F-F}{n}\ (e>1),\quad
\mathbf v_\infty=\mathbf v_R-\mathbf v_\mathrm M,\quad
v_{\mathrm p}=\sqrt{\frac{\mu(1+e)}{q}},\quad
\Delta v_\mathrm{parent}=\left|v_\mathrm p-v(q,a_\mathrm{orbit})\right|.
\tag{8a}
```

$\mathbf v_R$ は $R$ での円錐曲線の速度です（動径成分は $\pm\sqrt{\mu/p}\,e\sin\theta$ で、上りは外向き、下りは内向き。接線成分は月の面の中で $\sqrt{\mu/p}(1+e\cos\theta)$）。月側の噴射は、この $v_\infty$ での双曲線の近点の噴射（式 8）で、惑星間の捕獲と同じ関数です。結果には $C_3$（親 → 子は $v_\mathrm p^2-2\mu/q$、子 → 親は $v_\infty^2$）と、`departure_declination` として、親 → 子では到着の日の月の、親の赤道に対する赤緯（月の位置を含む面を持つ最小のパーキング軌道の傾斜角）、子 → 親では月の赤道に対する漸近線の赤緯を載せます。親の円錐曲線の端の超過速度は 0 と報告します。**遠点を過ぎる到着は扱いません**: $q$ と $R$ を結ぶ最小エネルギーの楕円の半周（ホーマンの半周）より長い飛行時間はそのことを述べるエラーで、$e$ が 1000 を超えるほど短い時間もエラーです。黙って丸めることはしません。この遷移では `[[transfer.flybys]]` は拒否されます。狙うのは月の中心で、影響圏の通過は飛ばず、月と太陽の引力の摂動は扱いません。

`departure_by = "launcher"` では脱出噴射を数えませんが、$C_3$、$v_\infty$、赤緯は結果に残ります。`[[transfer.flybys]]` があると、遷移は Lambert の弧の連鎖で、各フライバイで瞬間的につなぎます。

![フライバイの漸近線と偏向角](../../assets/figures/propulsion-flyby.svg)

*双曲線は超過速度を $\delta$ だけ曲げます。必要な近点半径 $r_\mathrm p$ は、$\delta$ と 2 つの超過速度から決まります。*

双曲線は速度を $2\arcsin(1/e)$、$e=1+r_\mathrm pv_\infty^2/\mu$ だけ曲げ、片側ごとに半偏向角を数えます。近点半径 $r_\mathrm p$ は、半偏向角の和が、入りと出の超過速度のなす偏向角 $\delta$ になる値です。$\delta$ が最小半径 $r_\mathrm{min}=R+h_\mathrm{min}$ で得られる偏向より大きければ、その偏向を実現できないと報告します。動力ありの場合は、$r_\mathrm{min}$ で足りない角の弦を求め、近点の噴射の追加分として見積もります。

```math
\delta(r_\mathrm p)=\arcsin\frac1{1+r_\mathrm pv_\mathrm{in}^2/\mu}+\arcsin\frac1{1+r_\mathrm pv_\mathrm{out}^2/\mu},\qquad
\Delta v_\mathrm{flyby}=\left|\sqrt{v_\mathrm{out}^2+\tfrac{2\mu}{r_\mathrm p}}-\sqrt{v_\mathrm{in}^2+\tfrac{2\mu}{r_\mathrm p}}\right|.
\tag{9}
```

両側の速さが等しければ、$r_\mathrm p=(\mu/v_\infty^2)(1/\sin(\delta/2)-1)$ で $\Delta v_\mathrm{flyby}=0$（弾道的）です。足りない偏向の費用は $\Delta v_\mathrm{short}=2v_\mathrm{out}\sin((\delta-\delta_\mathrm{max})/2)$、$\delta_\mathrm{max}=\delta(r_\mathrm{min})$ です。`powered = false` では両方を ΔV、推薬、バジェットから外します。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `delta_v`、`ideal_delta_v` | m/s | 有限噴射の損失込みの ΔV と、損失を除いた ΔV |
| `transfer_time`、`burn_time`、`propellant` | s、s、kg | 経過時間、噴射の時間、推薬 |
| `mass_before`、`mass_after`、`before`、`after` | kg、m、rad | 質量と、前後の軌道 |
| `dated_transfer` | 各種 | 飛行時間、$C_3$、$v_\infty$、赤緯、フライバイ（月の遷移では、親側の端の $v_\infty$ は 0） |
| そのほかの出力 | | `burns[]`、`propagation`、`total_delta_v`、`total_propellant`、`initial_mass`（列の初期質量。共通の前提を参照。搭載量を書くと、乾燥質量に書いた搭載量を足した値） |

### 検査と判定

直接書いた `delta_v` は `impulsive` と `low_thrust` で使えます。`finite_burn` または `propagated` と組み合わせると、`fune check` と解析の両方でエラーになります。目標の傾斜角は有限とし、到着天体の中心から測った捕獲軌道の半径は近点・遠点ともに正で有限とします。次の検査は警告です。

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `dated_transfer_plane` | — | — | 出発の赤緯の絶対値（親の天体からその月への遷移では、その日の月の赤緯の絶対値）が、パーキング軌道の傾斜角 $i$ に対する $\min(i,\pi-i)$ を超えます。必要な軌道面の変更は見積もりの対象外です。 |
| `dated_transfer_timing` | — | — | 前のマヌーバの終わりが `departure` より後 |
| `swing_by_turn` | — | — | 必要な偏向が最小高度での最大の偏向を超えます。動力ありの場合は不足分を近点の噴射に加え、動力なしの場合は報告してバジェットから外します。 |
| `swing_by_unpowered` | — | — | 動力なしのフライバイで、数えなかった噴射が $10^{-3}$ m/s を超える |
| `finite_burn_arc` | — | — | 噴射が半周を超え、損失を見積もっていない |

### 計算例

デモ `fixtures/demo-6u`（$\mu=3.986004418\times10^{14}$ m³/s²、乾燥質量 5.548 kg、`EPT` は $F=1.2$ mN、$I_\mathrm{sp}=1200$ s で $v_\mathrm e=11\,767.98$ m/s）は、高度 550 km の円軌道から、`RAISE`（`low_thrust`、600 km まで）、`DEORBIT`（`impulsive`、近地点を 250 km まで）と続きます。`DEORBIT` を `MARS`（`--body mars --altitude "300 km"`、2028-12-10 から 2029-09-25、DE440 あり）に置き換えたコピーは $v_{\infty,\mathrm{dep}}=3477.419$ m/s（$C_3=12\,092\,443\ \mathrm{m^2/s^2}$）です。

| 量 | 式 | 値 |
|---|---|---|
| `RAISE` の ΔV（$a_0=6\,928\,137$ m、$a_1=6\,978\,137$ m） | (6) | $7585.0885-7557.8652=27.2233$ m/s（プログラムは 27.22332863） |
| `DEORBIT` の ΔV（$r_\mathrm a=6\,978\,137$ m、$r_\mathrm p=6\,628\,137$ m） | (5) | $7557.8652-7460.0248=97.8404$ m/s（プログラムは 97.84039482） |
| `DEORBIT` の噴射前の質量と推薬 | (1) | $5.548\,e^{97.84039/11767.98}=5.594319$ kg、0.046319 kg |
| 高度 600 km の軌道（$r=6\,978\,137$ m）からの脱出 | (8) | $11\,239.889-7557.865=3682.023$ m/s（プログラムは 3682.0234） |
| 高度 300 km の火星軌道への捕獲（$\mu_\mathrm M=4.282837\times10^{13}$、$r=3\,696\,190$ m、$v_\infty=3171.190$ m/s） | (8) | $5764.615-3403.993=2360.622$ m/s |
| 金星のフライバイ、$v_\infty=5$ km/s、$\delta=60^\circ$ | (9) | $r_\mathrm p=\mu/v_\infty^2=12\,994\,360$ m、噴射なし |

火星への低推力 (6a): `RAISE` と `DEORBIT` を外して `SPIRAL` を足したコピー（`fune maneuver add SPIRAL --category insertion --method low_thrust --thruster EPT --body mars --altitude "300 km"`）。$\mu_\mathrm{Sun}=1.32712440018\times10^{20}$ m³/s²、軌道半径は 1.0000026 AU と 1.5237104 AU なので $v_{r_1}=29\,784.653$、$v_{r_2}=24\,129.143$ m/s、$\Delta i=1.850^\circ$ です。

| 量 | 式 | 値 |
|---|---|---|
| 550 km からの脱出（$a_0=6\,928\,137$ m） | (6a) | $\sqrt{\mu/a_0}=7585.0885$ m/s（プログラム 7585.08854） |
| 太陽のまわり | (6a) | $\sqrt{5655.510^2+4v_{r_1}v_{r_2}\sin^2(\pi\Delta i/4)}=5816.57$ m/s（プログラム 5816.5736） |
| 火星の 300 km への捕獲（$a_2=3\,696\,190$ m） | (6a) | $\sqrt{4.282837\times10^{13}/a_2}=3403.9928$ m/s |
| 合計・推薬・時間 | (1) | 16 805.655 m/s、$5.548(e^{16805.655/11767.98}-1)=17.591$ kg、$17.591\cdot11767.98/0.0012=1.725\times10^8$ s（5.47 年） |

6U のデモではこれは飛べません。結果はキセノン 17.6 kg と 5 年半で、この見積もりが返したい答えそのものです。

日付つきの地球 → 月（テスト `hand_calculation_to_child`）: 高度 200 km の円のパーキング軌道（$q=6\,578\,137$ m）、月の状態は文字どおりの値 $\mathbf r_\mathrm M=(-2.9,2.1,1.2)\times10^8$ m、$\mathbf v_\mathrm M=(-500,-800,450)$ m/s（$R=377\,624.152$ km、赤緯 $18.5285^\circ$）で、離心率を $e=0.97$ と決め、飛行時間をそこから出します。

| 量 | 式 | 値 |
|---|---|---|
| $a=q/(1-e)$、$\cos E=(1-R/a)/e$ | (8a) | $219\,271.233$ km、$E$ は $-0.99554948$ から |
| $T=(E-e\sin E)/n$ | (8a) | $286\,722.438$ s（3.3185 日）。この $T$ から解は $e=0.97$ に戻ります |
| $v_\mathrm p$、円の速さ、噴射 | (8a) | $10\,925.732-7784.262=3141.470$ m/s |
| 月での $v_\infty$（月の面の中で $v_r=506.982$、$v_t=190.324$ m/s から $\mathbf v_\mathrm M$ を引く） | (8a) | $951.778$ m/s |
| 高度 100 km の月周回軌道への捕獲（$\mu_\mathrm{Moon}=4.9028\times10^{12}$、$r=1\,837\,400$ m） | (8) | $\sqrt{951.778^2+2\mu/r}-\sqrt{\mu/r}=865.006$ m/s |

解析式の暦の日付での 4 日の遷移では、到着のときの月が近地点に近い（364 252 km）と 3127.6 m/s と 845.5 m/s、遠地点に近い（404 645 km）と 3142.1 m/s と 834.8 m/s です。同じ飛行時間で遠い月に届くには出発が速くなり、近地点で速い月は $v_\infty$ と捕獲の噴射を大きくします。文献: アポロの月遷移軌道投入（TLI）の噴射は 3.05〜3.25 km/s です（Wikipedia "Trans-lunar injection"、NASA "Apollo By the Numbers" を引用。この文書のために読みました）。月周回軌道投入の値は、読める出典が見つからなかったので、その噴射は手計算と下の極限だけに基づきます。

### 限界

- 近点線は揃っていて、面の変更は 1 回の噴射にしか合わせません。日付のない天体間の遷移はホーマンの見積もりで、日付つきはパッチドコニックです。
- 天体とその子の天体の間の日付つきの遷移は、月の中心を狙うパッチドコニックです。影響圏の通過は飛ばず、巡航中の第三の天体の摂動は無く、出発は月の軌道面と同一面です（報告する赤緯は、パーキング軌道の傾斜角の下限にすぎません。面の赤道に対する傾斜角はそれより大きくなります）。遠点を過ぎる到着は扱わず、フライバイは拒否します。`propulsion.transfer_check`（太陽と惑星の巡航の確認）と `transfer` の軌道の出どころはこの遷移を扱わず、`propulsion.launch_window` は探索しません（一覧は空です）。
- 解析的な低推力（式 6）は `sunlit_only` と `duty` を守りません。有限噴射は一次の損失です。
- 天体間の渦巻き (6a) は、円軌道どうし・ほぼ同一平面の見積もりです。脱出と捕獲は無限遠までとするので、わずかに大きめに出ます（実際の渦巻きは影響圏の縁で終わります）。推力は一定で、太陽電池の電力が太陽からの距離で落ちる効果は入れません。面の角は日付でなく J2000 の平均の軌道面のものです。軌跡も日付もないので、蝕・電力・熱・通信の解析は、マヌーバの前後の軌道を使い続けます。推薬と所要時間の目安です。日付つきの低推力と、形を仮定した軌跡はまだありません。
- `propagated` は 1 つの観測量しか検査せず、天体間の遷移はできません。

### 検証とソース

手計算と文献との比較があり、例として `lambert_matches_vallado_example_7_5` があります。天体間の渦巻きには `spiral_tests.rs`（astro: 脱出の極限と円軌道の速さの比較、$a_1$ を非常に大きくした `edelbaum`。解析: 地球 → 火星の 3 区間・推薬・時間の手計算）と、`heliocentric_spiral_matches_edelbaum_about_the_sun`（太陽のまわりを 1.000 → 1.524 AU まで推力を入れて数値伝播すると 5655.99 m/s で、式 (6) の 5655.51 m/s と 0.01 % で一致します。1 つの惑星のまわりの同じ比較は `propagated_raise_matches_low_thrust_within_one_percent`）があります。月の遷移には、`hand_calculation_to_child` と `hand_calculation_to_parent`（上記）、`circular_moon_at_hohmann_time_reproduces_the_patched_conic`（平均距離の円軌道の月とホーマンの飛行時間で、日付なしのパッチドコニックの噴射に相対 $10^{-9}$ で一致します。共通の式の丸めの範囲です）、`perigee_and_apogee_arrivals_differ_as_expected` があります（[child](../../../crates/lib/astro/src/transfer/child.rs)）。ソースは [maneuvers.rs](../../../crates/lib/analysis/src/propulsion/maneuvers.rs)、[sequence.rs](../../../crates/lib/analysis/src/propulsion/sequence.rs)、[lambert.rs](../../../crates/lib/astro/src/transfer/lambert.rs) です。

## propulsion.transfer_check 遷移の多体の確認

### 何に答えるか

Lambert の弧は太陽のまわりの二体の解です。ほかの惑星が探査機を引っ張っても、巡航は目標天体に届くでしょうか。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 日付つきの遷移 | 距離、影響圏、余裕 (10) | ずれ、最接近 | `transfer_check_arrival_miss` |
| 暦（DE440） | | 余裕 $\mathcal R$（暦が DE440 になるのは、遷移が読むすべての天体（出発・到着・フライバイの天体と親）を表が覆うときだけです。太陽と月だけの表では DE440 とは言いません） | `transfer_check_closest_approach` |
| | | 到着の超過速度の差 | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 日付つきの遷移 | | | `[transfer]` のあるマヌーバ | なし（結果は空の一覧） |
| 暦 | | | 日付を覆う DE440 があれば DE440 | 解析式（数値は出すが判定しない） |

### 式

巡航は出発の日の出発天体の中心から、Lambert の出発速度で始め、太陽のまわりを太陽と惑星の点質量の重力のもとで伝播します。出発天体と到着天体の重力は入れません。両端の影響圏の中はパッチドコニックの噴射が代わりを務めるためです。地球は端でなければ第三体として入れ、地球自身の重力定数だけを使います（月は含めません）。フライバイのある遷移は脚ごとに、各脚の Lambert の速度から確認し、脚はつなぎません（注記 `legs_not_chained`）。したがってずれは、天体の中心を狙った軌道をほかの惑星がどれだけ押すかを表すもので、フライバイの設計ではありません。

最接近は、探査機の位置 $\mathbf r(t)$ と目標天体の位置 $\mathbf r_\mathrm b(t)$（m）の距離 $d(t)$ の最小値で、粗い最小の周りを伝播し直して詰めます。ずれは到着の日の $d$ で、伝播した到着の超過速度を Lambert の値と比べます。影響圏（Laplace）は天体の軌道半径 $a_\mathrm b$ と、重力定数 $\mu_\mathrm b$、$\mu_\mathrm{parent}$ から求めます。

```math
d(t)=\lVert\mathbf r(t)-\mathbf r_\mathrm b(t)\rVert,\qquad
r_\mathrm{SOI}=a_\mathrm b\left(\frac{\mu_\mathrm b}{\mu_\mathrm{parent}}\right)^{2/5},\qquad
\mathcal R=\frac{r_\mathrm{SOI}}{d}-1 .
\tag{10}
```

最小が探した期間の端のままなら、注記 `closest_approach_at_end` が示します。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `transfers[]` | | 遷移ごと。フライバイがあれば脚（`leg`）ごと |
| `miss_distance`、`arrival_soi_radius`、`miss_in_soi_radii` | m、m、1 | 到着時のずれと影響圏 |
| `closest_approach_distance`、`closest_approach_time`、`closest_approach_epoch` | m、s、日付 | 最接近 |
| `v_inf_arrival_lambert`、`v_inf_arrival_propagated`、`v_inf_arrival_difference` | m/s | 到着の超過速度と、ベクトルの差の大きさ |
| `perturbers`、`notes`、`checks`、`series` | | 第三体、注記、判定、軌跡 |

### 検査と判定

暦が DE440 のとき（`judged`）だけ判定します。各検査の余裕は式 (10) の $\mathcal R$ で、ずれまたは最接近を $d$ とします。余裕は報告しますが、判定は決めません。

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `transfer_check_arrival_miss` | $\mathcal R$ | — | ずれ $>r_\mathrm{SOI}$。目標への補正か軌道修正が要る（ΔV には数えない） |
| `transfer_check_closest_approach` | $\mathcal R$ | — | 最接近 $>r_\mathrm{SOI}$。補正なしでは影響圏に届かない |

解析式の暦では、暦の誤差（火星で約 $10^5$ km）がずれと同程度なので、数値は出しますが判定しません（`analytic_ephemeris_not_judged`）。

### 計算例

標準のデモは地球軌道のマヌーバだけなので、`transfers` は空です。`MARS` を足したコピー（`propulsion.maneuvers` を参照）は、DE440 で判定されます。第三体は水星、金星、木星、土星、天王星、海王星で、地球と火星は端です。

| 量 | 式 | 値 |
|---|---|---|
| 火星の $r_\mathrm{SOI}$（$\mu_\mathrm M/\mu_\mathrm{Sun}=3.2\times10^{-7}$） | (10) | 577 239 190 m |
| ずれ、最接近 | | 30 060 476 m、21 880 757 m（到着の日の 1.8 時間前） |
| $\mathcal R$（ずれ、最接近） | (10) | $577\,239\,190/30\,060\,477-1=18.2026$、$577\,239\,190/21\,880\,757-1=25.3811$、どちらも合格 |
| 到着の超過速度（伝播した値と Lambert の値） | | 3173.289 m/s と 3171.190 m/s、差は 3.99 m/s |

### 限界

- 各脚は独立した巡航です。目標への補正、捕獲の軌道、フライバイ天体の影響圏の中の飛行は扱いません。
- 最接近の探索は上に述べた期間に限り、月は別の第三体として入れません。

### 検証とソース

`propulsion/transfer_check_tests.rs`（`arrival_v_inf_follows_the_lambert_transfer`、境界を含む判定の規則）と `astro/src/transfer/cruise/tests.rs`（`sun_only_propagation_reproduces_lambert_arrival`、エネルギーと角運動量の保存）があります。ソースは [transfer_check.rs](../../../crates/lib/analysis/src/propulsion/transfer_check.rs) と [cruise.rs](../../../crates/lib/astro/src/transfer/cruise.rs) です。

## propulsion.launch_window 打ち上げの窓（日付の探索）

### 何に答えるか

惑星間遷移は、どの出発日と到着日の組が、ΔV でも $C_3$ でも最も安いでしょうか。格子はポークチョッププロットの元の数値です。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 天体の組、フライバイ | 飛行時間の範囲、会合周期 (11) | 日付の格子 | `analytic_ephemeris` |
| 出発の窓 | 探索の目的関数 (12) | ΔV の最小、$C_3$ の最小 | `minimum_at_grid_edge` |
| 飛行時間の範囲、格子の点数 | | 書かれた日付とその超過分 | `unpowered_flyby_not_ballistic` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 天体の組、フライバイ、軌道 | | | 同じ親を回る天体を `target.body` に持つマヌーバと、任意の `[[transfer.flybys]]` | なければ空の結果 |
| 窓の始めと長さ | $t_0,S$ | 日付、s | `analysis.propulsion.launch_window.departure_start`、`departure_span` | 書かれた出発の日から窓の半分を引いた日（なければ最初の元期）。会合周期 1 つ分 |
| 飛行時間の範囲 | $T_\mathrm{min},T_\mathrm{max}$ | s | `time_of_flight_min`、`time_of_flight_max` | ホーマン時間の 0.5 倍と 1.5 倍（フライバイがあれば、書かれた飛行時間） |
| 軸ごとの点の数 | $N_\mathrm d,N_\mathrm a$ | 1 | `departure_steps`、`arrival_steps` | 100（フライバイ 1、2、3 回で 60、36、20） |

### 式

格子の点ごとに、その日付でマヌーバの計画を呼ぶので、各点はその日付をマヌーバに書いたときの `propulsion.maneuvers` と同じです。報告する ΔV は理想の値（脱出、フライバイの噴射、捕獲の合計。有限噴射の損失は除く）で、日付を外したマヌーバ前の軌道から求めます。出発の点は $t_0$ から $S$ の幅の $N_\mathrm d$ 個の日付、到着の点は $t_0+T_\mathrm{min}$ から $S+(T_\mathrm{max}-T_\mathrm{min})$ の幅の $N_\mathrm a$ 個の日付です。飛行時間が範囲に入る点だけを解き、解けない点には値がありません。

![出発と到着の日付の格子](../../assets/figures/propulsion-porkchop.svg)

*飛行時間の範囲に入る格子点が、費用の曲面をサンプル化します。等高線と最小の点は模式です。*

出発 $t_\mathrm d$ と到着 $t_\mathrm a$（s）、天体の軌道周期 $P_1,P_2$、パッチドコニック遷移のホーマン時間 $T_\mathrm H$ とします（フライバイがあれば、書かれた飛行時間から決めます）。

```math
T_\mathrm{min}\le t_\mathrm a-t_\mathrm d\le T_\mathrm{max},\qquad
S_\mathrm{syn}=\left|\frac1{P_1}-\frac1{P_2}\right|^{-1},\qquad
(T_\mathrm{min},T_\mathrm{max})=(0.5,\,1.5)\,T_\mathrm H .
\tag{11}
```

既定の窓の長さ $S$ は $S_\mathrm{syn}$ で、最小は格子の最良の点です。最小化する $J$ は、動力なしのフライバイがあると報告する ΔV と一致せず、超過速度が揃う日付へ探索が向かいます。

```math
J=\Delta v_\mathrm{counted}+\sum_{k\in\text{unpowered}}\Delta v_{\mathrm{flyby},k}.
\tag{12}
```

$\Delta v_\mathrm{counted}$ は脱出、動力ありのフライバイ、捕獲の噴射で、報告する ΔV は動力なしの項を除いた $\Delta v_\mathrm{counted}$ です。フライバイが 3 回までのときは、格子点ごとにフライバイの日付も、等間隔の格子の種からの局所的なコンパス探索で最適化し、最小は $J$ の局所最小から小さい順に最大 6 つを、全部の日付で詰めます。探索は決定的で、$C_3$ の最小は詰めません。日付が書かれたマヌーバでは、`written` がその点と最小に対する超過分を報告します。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `windows[].grid` | 日付、各種 | `departures`、`arrivals` と、層 `delta_v`（m/s）、`c3`（m²/s²）、`v_inf_departure`、`v_inf_arrival`（m/s）、`departure_declination`（rad）。行優先で、出発が行、到着が列 |
| `minimum_delta_v`、`minimum_c3`、`written` | 各種 | 各点と、書かれた点およびその最小に対する超過分 |
| そのほかの出力 | | `span`、`synodic_period`、`hohmann_time`、`evaluated_cells`、`solved_cells`、`flyby_search`、`points` |

### 検査と判定

探索は判定ではなく注記を出します。

| 注記 | 意味 |
|---|---|
| `analytic_ephemeris` | 解析式の暦を使う。日付が数日ずれることがある |
| `declination_above_inclination` | ΔV が最小の点の出発の赤緯の絶対値が軌道面の上限 $\min(i,\pi-i)$ を超えます。必要な軌道面の変更は見積もりの対象外です。 |
| `minimum_at_grid_edge` | 最小が格子の端または解けない点に接する。窓を広げると下がるかもしれない |
| `written_dates_unsolved`、`written_flyby_infeasible` | 書いた日付が解けない、または書いたフライバイが十分に曲がれない |
| `unpowered_flyby_not_ballistic` | 最良の点でも動力なしのフライバイの噴射が $10^{-3}$ m/s を超える。報告する ΔV はその分だけ小さい |
| `refinement_incomplete` | 詰めが上限に達した |

### 計算例

デモには惑星間のマヌーバがないので、`windows` は空です。`MARS` のコピー（`propulsion.maneuvers` を参照。書かれた日付は 2028-12-10 と 2029-09-25）は、DE440 で次の結果になります。

| 量 | 式 | 値 |
|---|---|---|
| ホーマン時間と範囲 | (11) | $T_\mathrm H=22\,366\,454$ s、$T_\mathrm{min}=11\,183\,227$ s、$T_\mathrm{max}=33\,549\,680$ s |
| 会合周期と窓 | (11) | 67 385 828 s（779.9 日）。2027-11-16T00:51:26Z から 2030-01-03T23:08:34Z。出発の間隔 $67\,385\,828/99=680\,665$ s（7.88 日） |
| 格子点 | | 10 000 点のうち 2452 点が範囲に入り、すべて解ける |
| ΔV の最小 | | 5807.69 m/s、2028-11-20T07:18:58Z から 2029-09-21T02:28:45Z、飛行時間 26 334 587 s、$C_3=3040.587^2=9\,245\,169\ \mathrm{m^2/s^2}$ |
| $C_3$ の最小 | | 9 022 918 m²/s²（$3003.817^2$）、2028-11-28 から 2029-10-01、ΔV 5835.64 m/s |
| 書かれた日付 | | 6042.65 m/s、$C_3=12\,092\,443$。最小に対して 234.95 m/s、3 069 525 m²/s² 高い |

### 限界

- 格子は指定した範囲と窓だけを覆い、詰めは局所的なので、結果は大域的な最小の証明ではありません。モデルの文書はフライバイの試験例で、24、60、100 点のとき 8.26、7.95、7.97 km/s と報告しています。
- 実現可否はパッチドコニックで判定します。フライバイの天体とオプションは書かれたとおりで、探索は天体を選びません。
- Lambert の弧は周回数 0 です。解析式の暦では日付が数日ずれることがあります。

### 検証とソース

`propulsion/launch_window/tests.rs`（`grid_points_equal_the_maneuvers_analysis_for_those_dates`、`minimum_c3_lies_in_the_hohmann_range`）が、格子を `propulsion.maneuvers` と範囲に照らして確かめます。ソースは [launch_window.rs](../../../crates/lib/analysis/src/propulsion/launch_window.rs)、[grid.rs](../../../crates/lib/analysis/src/propulsion/launch_window/grid.rs)、[chain.rs](../../../crates/lib/analysis/src/propulsion/launch_window/chain.rs) です。

## propulsion.orbit_history 軌道の推移

### 何に答えるか

公称のマヌーバの列のなかで、各時刻に探査機はどの軌道にいて、質量はいくらでしょうか。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 初期軌道、元期 | 始めの時刻、高度 (13) | 軌道の区間 | — |
| マヌーバ | | 時系列: 高度、傾斜角、質量 | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 初期軌道と元期 | | 日付 | 設計の軌道 | 必須 |
| マヌーバ | | | `maneuvers/`、実行順 | `propulsion.maneuvers` と同じ |

### 式

最初のマヌーバは最初の軌道の元期に始まり、次のマヌーバは前のマヌーバが終わったときに始まります（待ち時間なし）。数値伝播でないマヌーバは、遷移時間のあとに終わり、目標の長半径、離心率、傾斜角の軌道に移ります。ほかの要素（昇交点赤経、近地点引数、平均近点角）は前の軌道をその時刻まで進めた値で、質量はマヌーバのあとの質量です。`propagated` のマヌーバは、保存した状態（約 1 周回に 1 つ。`thrusting` の印を付けます）ごとに区間を足し、そのあとに終わりの要素（J2 では周回平均）から最後の区間を足します。日付のない天体間の低推力（渦巻きの見積もり）は軌道を伝播しないので、遷移時間が分かっていて正なら、その間は出発の軌道を仮置きにした `estimated` の印の区間とし、そのあとに到着の区間が続きます。遷移時間が無い（スラスタを与えないなど）ときは `estimated` の区間を作らず、マヌーバの始まりの時刻に到着の区間を置きます。ある時刻の引き当ては、その時刻以前に始まった最後の区間を使います。

マヌーバ $j$ に対し、それ以前の各マヌーバ $i$ の遷移時間を $T_i$（数値伝播では積分の所要時間）とします。区間の始めの時刻（最初の元期からの s）と、区間の軌道の高度（m）は次のとおりです。

```math
t_j=\sum_{i<j}T_i,\qquad h_\mathrm p=a(1-e)-R,\qquad h_\mathrm a=a(1+e)-R .
\tag{13}
```

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `history.segments[]` | s、各種 | 始めの時刻、マヌーバ、`thrusting`、質量、軌道 |
| `maneuvers_end` | s | 最後のマヌーバの終わり |
| `propagated` | | 数値伝播したマヌーバの ID |
| `series` | s、m、rad、kg | `altitude`（平均の長半径から半径を引いた値）、`inclination`、`mass` |

### 検査と判定

ありません。マヌーバの入力が不正なら解析は失敗します。

### 計算例

`RAISE` の低推力の噴射は 127 060.231 s で、`DEORBIT` はインパルスで遷移時間が 0 です。プログラムは区間の始めを 0、127 060.23098、127 060.23098 s と出力します。

| 量 | 式 | 値 |
|---|---|---|
| $t_2$、`maneuvers_end` | (13) | $127060.23098+0=127\,060.23098$ s |
| $h_\mathrm p$（$a=6\,803\,137$ m、$e=0.025723$） | (13) | $6\,803\,137\times0.974277-6\,378\,137=250\,000$ m |
| $h_\mathrm a$ | (13) | 600 000 m |
| 時系列の平均高度 | | 425 km |
| 区間の始めの質量 | | 5.60728、5.59432、5.54800 kg |

### 限界

推移が並べるのは、離散的な解析的変化と、サンプル化した推力つきの弧です。マヌーバ間の待ち時間は計画せず、日付つきの遷移は遷移時間を通してしか反映しません。

### 検証とソース

`propulsion/propagated_tests.rs::orbit_history_follows_the_propagated_raise` が、推移が積分した上昇に従うことを確かめ、`history.rs` には引き当ての単体テストがあります。ソースは [orbit_history.rs](../../../crates/lib/analysis/src/propulsion/orbit_history.rs) と [history.rs](../../../crates/lib/analysis/src/propulsion/history.rs) です。

## propulsion.propellant 推薬

### 何に答えるか

設計の列のためにどれだけの推薬を積み、使わずに残る量はいくらで、タンクに収まるでしょうか。搭載量を書いたとき（タンクに `propellant_mass` がある）は、それをマヌーバごとにどう使って減らし、最後にいくら残り、途中で足りなくならないでしょうか。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 乾燥質量、マヌーバ | 設計の列 (1)、(2) | 使う推薬 $m_\mathrm u$、残留 $m_\mathrm r$ | `tank_volume` |
| マージン、残留割合 | 積載量、容積、余裕 (14) | 積載量 $m_\mathrm{load}$、`wet_mass` | `tank`、`density` |
| タンクの容積、密度 | マヌーバごとの引き出し (15) | 容積の余裕 $\mathcal R_V$、マヌーバごとの引き出し | `thruster`、`tank_unused` |
| 書いた搭載量（任意） | 残量、残留、余り (16) | 使った量、残量、使える余り、余りの $\Delta v$ | `load_unwritten`、`propellant_exhausted`、`propellant_margin` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 乾燥質量、マヌーバ | $m_\mathrm d$ | kg | `analysis.propulsion.dry_mass`、または部品の総質量と、マヌーバの列 | 必須 |
| マージン、残留 | $f_\mathrm{dv},f_\mathrm r$ | 1 | `analysis.propulsion.dv_margin`、`residual_fraction` | 0.10、0.03 |
| タンクの容積 | $V$ | m³ | 役割 `propellant_tank` の部品の `tank_volume` | 必須 |
| 書いた搭載量 | $m_\mathrm{load}$ | kg | 役割 `propellant_tank` の部品の `propellant_mass`（`fune set XE_TANK.propellant_mass "112 g"`） | なければ、必要な量を積む |
| 推薬の名前、密度 | $\rho$ | kg/m³ | タンクの `propellant`、`propellant_density`、スラスタの `propellant` | 容積の検査には密度が要る |
| スラスタのタンク | | | 役割 `propulsion_thruster` または RCS の `thruster` の部品、またはマヌーバが `thruster` に指す部品の `tank` | 書かなければ、同じ推薬の任意のタンク |
| RCS のアンロード | | | `propulsion.dv_budget` と同じ。RCS のスラスタがタンクを指すと供給される | 任意 |

### 式

設計の列はマージンと残留を含めて式 (1) を当てます（共通の前提を参照）。残留はマヌーバが使った推薬の割合 $f_\mathrm r$ で、タンクと配管に残ります。推薬は名前ごとにまとめ、設計に名前が 1 種類しかなければ、名前のないスラスタとタンクもその推薬とみなします。

タンクを指すスラスタは、推薬をすべてそのタンクから取ります（一覧にないタンクは誤りです）。指さないスラスタは、その推薬のタンクのうちどのスラスタにも指されていないタンクから取り（すべて指されていればすべてから）、容積の比で分けます。残留は各スラスタの積載量に足すので、1 つのスラスタだけが使うタンクは、使う推薬の $(1+f_\mathrm r)$ 倍を積みます。RCS のアンロードの推薬は、RCS のスラスタがタンクを指したときだけ含めます。区間ごとの推薬を質量流量 $F/v_\mathrm e$ の比で各スラスタのタンクに分け、$(1+f_\mathrm r)$ を掛けてタンクの積載量に足し（`unloading_propellant`）、`loaded_propellant` と `wet_mass` にも入ります。`usable_propellant`、`residual_propellant`、質量の列には入れません。

マヌーバの使う推薬（設計モード）を $m_\mathrm u$、残留を $m_\mathrm r$、すでに $(1+f_\mathrm r)$ を掛けたアンロードの積載量を $m_\mathrm{unl}$、タンクの積載質量を $m_\mathrm{load}$、密度を $\rho$、容積を $V$ とします。

```math
m_\mathrm r=f_\mathrm r\,m_\mathrm u,\qquad
m_\mathrm{load}=m_\mathrm u+m_\mathrm r+m_\mathrm{unl},\qquad
V_\mathrm{req}=\frac{m_\mathrm{load}}{\rho},\qquad
\mathcal R_V=\frac{V}{V_\mathrm{req}}-1 .
\tag{14}
```

`wet_mass` は初期質量 $m_0$（乾燥質量に使う推薬と残留を足した値）にアンロードの積載量を足した値です。推薬の組とタンクごとの容積検査には、タンクに割り当てたアンロードの積載量も含めます。組ではタンクの中で最初に見つかった密度を使い、タンクごとにはそのタンクの密度を使います。タンクごとの判定は、組の中のタンクをスラスタが名指す場合に行います。

**書いた搭載量。** どれかのタンクに `propellant_mass` があると、そのタンクで効く搭載量は書いた値です（`load_basis` は `written`。書かなければ `required` で、上の説明はそのまま成り立ちます）。列は $m_0=m_\mathrm d+\sum m_\mathrm{load}$ から始まり（共通の前提）、`loaded_propellant` は書いた搭載量の合計、`wet_mass` は $m_0$ です（アンロードの推薬は、それを入れるタンクの搭載量に含まれます）。設計の各マヌーバは、推薬 $m_{\mathrm p,i}$ を、スラスタが名指すタンクから、名指さなければその推薬のタンクのうちどのスラスタにも指されていないものから、容積の比で分けて引きます（上と同じ）。引き方は書いた量によらないので、あるタンクが空になっても別のタンクに残っていることがあります。タンク $k$ の $i$ 番目のマヌーバまでの累積の引き出しを $u_k(i)$ とします（RCS のアンロードの推薬は質量の列に入れず、最後のマヌーバのあとに引きます）。

```math
m_{\mathrm{rem},k}(i)=m_{\mathrm{load},k}-u_k(i),\qquad
m_{\mathrm{res},k}=f_\mathrm r\,u_k,\qquad
m_{\mathrm{sur},k}=m_{\mathrm{rem},k}-m_{\mathrm{res},k}=m_{\mathrm{load},k}-(1+f_\mathrm r)\,u_k .
\tag{15}
```

残留はこれまでの意味のまま、使った推薬の割合 $f_\mathrm r$ です（搭載量の割合ではありません）。列をちょうど終えられる搭載量は $(1+f_\mathrm r)\,u$ で、逆算した搭載量と同じです。使える余り $m_\mathrm{sur}$ はそれを超えて残った分で、搭載量の余裕です。組の余りが列の最後にもたらす追加の $\Delta v$ は、終わりの質量 $m_\mathrm{end}=m_\mathrm d+\sum_k m_{\mathrm{rem},k}$ と、その組から最後に推薬を引いたスラスタの排気速度 $v_\mathrm e$ で次の式です（余りが 0 以下なら 0）。

```math
\Delta v_\mathrm{sur}=v_\mathrm e\ln\frac{m_\mathrm{end}}{m_\mathrm{end}-m_\mathrm{sur}} .
\tag{16}
```

搭載量を書かないときの搭載量はちょうど $(1+f_\mathrm r)\,u$ なので、残量は残留に等しく、余りは 0 です。密度のないタンクは容量と比べられません（`density` の警告）。容積の余裕は効く搭載量に一般化され、$\mathcal R_V=V/V_\mathrm{load}-1$、$V_\mathrm{load}=m_\mathrm{load}/\rho$ です（必要な量を積むときは (14) と同じ値で、判定の文は "needs" でなく "loaded" になります）。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `nominal_propellant` | kg | 公称の列の推薬 |
| `usable_propellant`、`residual_propellant` | kg | 設計で使う推薬と、使わずに残る推薬 |
| `loaded_propellant`、`unloading_propellant`、`wet_mass` | kg | 積載の合計（使う推薬、残留、アンロードの積載量）、そのうちアンロード分、乾燥質量に積載量を足した値 |
| `groups[]`、`tanks[]` | kg、m³、1 | 推薬とタンクごとの、積載量、容積、`capacity`、余裕 |
| `load_basis` | | `written` か `required`。`loaded_propellant` の出どころ（組とタンクにもあります） |
| `remaining_propellant`、`usable_surplus` | kg | 列のあと（アンロードを引いたあと）にタンクに残る推薬と、残留を超えて残る量（書かなければ 0、足りなければ負） |
| `groups[]`、`tanks[]` の `loaded_propellant`（タンクは `loaded`）、`fill_ratio`、`used_propellant`、`remaining_propellant`、`residual_propellant`、`usable_surplus`、`groups[]` の `surplus_delta_v` | kg、1、m/s | 効く搭載量、容量に対する割合、引き出し (15)、(16)。`required` と `required_volume` は列が必要とする量のままです |
| `uncounted_load` | | 計算できない RCS のアンロードの推薬のうち、積載量を書いていないタンクの分。積載質量とウェット質量に入っていません（検査を参照）。あるときだけ出ます |
| `uncounted_use` | | 同じく、積載量を書いたタンクの分。質量は決まっていますが、使う量と残る量に入っていません。あるときだけ出ます |
| `maneuver_draws[]` | kg | マヌーバごとの、前後の質量、`drawn_propellant`、引いたタンクごとの量とそのタンクの残り |

搭載量を書いたとき、`residual_propellant` は使えない分 $f_\mathrm r\,m_\mathrm u$ で、残った分の全部ではありません。上の欄は、搭載量を書かなくても同じ意味で出ます。

### 検査と判定

余裕の判定は、0 未満が違反、0.10（`TANK_MARGIN_WARNING`）未満が警告、それ以外は合格です。

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `tank_volume`（組、およびスラスタがタンクを指すか搭載量を書いたときはタンクごと） | $\mathcal R_V$ | $\mathcal R_V<0$（書いた搭載量が容量を超える） | $\mathcal R_V<0.10$ |
| `propellant_exhausted`（書いた搭載量） | $m_\mathrm{sur}$ | タンクが足りない。累積の引き出し $(1+f_\mathrm r)\,u_k(i)$ が搭載量を超える最初のマヌーバと不足量を示す（アンロードの推薬だけが超えるなら、そのことを示す） | — |
| `propellant_margin`（書いた搭載量） | $m_\mathrm{load}/((1+f_\mathrm r)\,u)-1$ | — | 0.10（`PROPELLANT_MARGIN_WARNING`）未満 |
| `load_unwritten`（書いた搭載量） | — | 推薬が要るタンクに `propellant_mass` がなく、別のタンクにはある | — |
| `tank` | — | 推薬が要るのに、その推薬を入れるタンクがない | — |
| `density` | — | — | どのタンクにも密度がなく、容積を検査しない（書いた搭載量でも同じ） |
| `thruster` | — | — | スラスタのないマヌーバの推薬は求めない |
| `tank_unused` | — | — | スラスタがタンクを指すが、このタンクはどれにも指されていない |
| `unloading_tank` | — | — | RCS のスラスタがタンクを指すが、そのアンロードの推薬を計算できない。または、どのフェーズでも RCS でアンロードしない |

**アンロードの推薬を計算できないとき。** RCS のスラスタがタンクを指すと、アンロードの推薬はそのタンクに入ります。その量が分からないときは、0 とはみなしません。スラスタ、そのタンク、理由 `reason`（`inputs_missing`: あるフェーズで `aocs.rw_unloading` の入力が足りない。`no_duration`: フェーズにもミッションにも期間がない。`not_unloadable`: `uncounted_phases` に挙げたフェーズで、角運動量を捨てられるスラスタがない。どのフェーズにも期間がない設計ではミッション全体を 1 つの区間として評価するので、一覧は空になる）を出します。どれが噴射するか分からないので、`inputs_missing` と `no_duration` ではタンクを指す RCS のスラスタすべて、`not_unloadable` ではそのフェーズ（またはミッション）で使えるものすべてが対象です。そのあとの扱いは、そのタンクに搭載量（`propellant_mass`）を書いてあるかで変わります。

書いていないタンク（`uncounted_load`）: 上の質量は、その推薬を含まない値です（ほかのタンクに搭載量を書いてあっても同じです）。推薬が増えると悪くなる判定は、`ok` ではなく警告にします（そのタンクの `tank_volume` など。違反は違反のままで、余裕の値は変えません）。[打ち上げの解析](structure.md)と [`orbit.decay`](orbit.md) も同じ扱いで、検査 `unloading_propellant` を足します。書いた積載量だけで質量が決まり（書いたタンクがあるか、マヌーバがない）、`propulsion.propellant` を計算できないときも、打ち上げの解析は止まらず、RCS のスラスタが指す（`tank` を読めなければ、指すかもしれない）積載量のないタンクについて警告します（`reason` は `propellant_not_computed`。その推薬が 0 と分かるときを除く）。推進用のスラスタがない `orbit.decay` も同じです。収納外形のように質量によらない判定には影響しません。質量バジェットには検査の一覧がないので、推薬込みの合計の判定を警告にし、`uncounted_load` の値を `propellant.uncounted_unloading` に出します。

書いてあるタンク（`uncounted_use`）: 質量は決まっているので、質量バジェット、打ち上げの解析、`orbit.decay` は注意を出しません。確かめられないのは余裕と寿命末期の残量だけで、`propellant_margin` を `ok` ではなく警告にし、`propulsion.mass_properties` が検査 `unloading_propellant` を足します。

入力がそろい、すべてのフェーズで角運動量を捨てられるときは、噴射しないスラスタの分は 0 です。どのフェーズでも RCS でアンロードしないときも 0 です。

### 計算例

既定のマージン 0.10 と残留 0.03、$m_\mathrm d=5.548$ kg、$v_\mathrm e=11\,767.98$ m/s、公称の $\Delta v=125.06372$ m/s とします。式 (2) から、$\phi=e^x-1$、$x=\Delta v_\mathrm{design}/v_\mathrm e$ として $m_\mathrm u=m_\mathrm d\phi/(1-f_\mathrm r\phi)$ です。

| 量 | 式 | 値 |
|---|---|---|
| 設計の $\Delta v$、$x$、$\phi$ | | $1.1\times125.06372=137.57010$ m/s、0.0116902、0.0117588 |
| $m_\mathrm u$ | (2) | $5.548\times0.0117588/(1-0.03\times0.0117588)=0.0652609$ kg（プログラムは 0.06526085655） |
| $m_\mathrm r$ | (14) | $0.03\,m_\mathrm u=0.0019578$ kg（プログラムは 0.00195782570） |
| $m_\mathrm{load}$ | (14) | 0.06721868 kg |
| `XE_TANK`（キセノン、1400 kg/m³、80 mL）の $V_\mathrm{req}$ | (14) | $0.06721868/1400=4.80133\times10^{-5}$ m³ |
| $\mathcal R_V$ | (14) | $8\times10^{-5}/4.80133\times10^{-5}-1=0.66620$、合格 |
| `wet_mass` | | 5.61521868 kg |

**搭載量を書くとき。** 同じ設計で満タン、`fune set XE_TANK.propellant_mass "112 g"` を書きます（80 mL × 1400 kg/m³ で、容量は 0.112 kg）。列は $m_0=5.548+0.112=5.660$ kg から始まり、設計の $\Delta v$ と $v_\mathrm e$ は上と同じです。始めの質量が重いので、同じ ΔV でも推薬が増えます。

| 量 | 式 | 値 |
|---|---|---|
| 終わりの質量 | (1) | $m_\mathrm{end}=5.660\,e^{-137.5701/11\,767.98}=5.594219$ kg |
| $m_\mathrm u$ | (1) | $5.660-5.594219=0.065781$ kg（プログラムは 0.06578131）。逆算では 0.065261 kg |
| $m_\mathrm{rem}$ | (15) | $0.112-0.065781=0.046219$ kg |
| $m_\mathrm{res}$、$m_\mathrm{sur}$ | (15) | $0.03\times0.065781=0.001973$ kg、$0.046219-0.001973=0.044245$ kg |
| $\Delta v_\mathrm{sur}$ | (16) | $11\,767.98\ln(5.594219/5.549974)=93.44$ m/s |
| $\mathcal R_V$ | (14) | $0$。満タンなので警告（0.10 未満） |
| `wet_mass` | | 5.660 kg。逆算では 5.615 kg |

`maneuver_draws` には、RAISE が 0.014385 kg を引いて 0.097615 kg が残り、DEORBIT が 0.051397 kg を引いて 0.046219 kg が残る様子が並びます。逆算した搭載量（0.06721868 kg）を書くと逆算のときの数値に戻り、残量は残留に等しく、余りは 0 です。

### 限界

- 容積とバルク密度は書かれた値のまま使います。ullage、加圧剤、温度、タンクの形は扱いません。
- 搭載量を書いたとき、同じ推薬を共有するタンクからの引き出しは、各タンクの量ではなく容積の比で分けます。空になるタンクは、ほかのタンクに振り替えず報告します。質量の列は必要な推薬のまま進みます（そのとき残量は負になります）。アンロードの推薬は、最後のマヌーバのあとに書いた搭載量から引き、これまでどおり質量の列からは引きません。
- タンクを指さなければ、RCS のアンロードの推薬はどのタンクにも入らず、`propulsion.dv_budget` に ΔV として現れるだけです。

### 検証とソース

`propulsion/tests.rs`（`propellant_with_margin_and_residual_by_hand`）と `propulsion/tank_tests.rs` が、積載量と余裕を確かめます。`propulsion/load_tests.rs` は、書いた搭載量を 1 段ずつ追い（質量、引き出し、残量、余りの ΔV）、書いた搭載量を逆算した搭載量に等しくした極限、足りない搭載量の不足量、2 つのスラスタが 2 つのタンクを指す場合、容積の比の分け方を確かめます。ソースは [propellant.rs](../../../crates/lib/analysis/src/propulsion/propellant.rs)、[load.rs](../../../crates/lib/analysis/src/propulsion/load.rs)、[tank_use.rs](../../../crates/lib/analysis/src/propulsion/tank_use.rs)、[tank_group.rs](../../../crates/lib/analysis/src/propulsion/tank_group.rs)、[load_checks.rs](../../../crates/lib/analysis/src/propulsion/load_checks.rs)、[tank_load.rs](../../../crates/lib/analysis/src/propulsion/tank_load.rs)、[unloading.rs](../../../crates/lib/analysis/src/propulsion/unloading.rs) です。

## propulsion.thruster_usage スラスタの使い方

### 何に答えるか

設計の列は各スラスタの定格を超えるインパルス、噴射時間、噴射回数を使うでしょうか。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 設計の列 | 時間、インパルス、余裕 (15) | 総インパルス $J$ | `total_impulse` |
| 定格 | | 噴射時間 $T$ | `firing_time` |
| 最小インパルスビット | | 噴射回数 | `firings` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 設計の列 | | | `propulsion.propellant` と同じ | 必須 |
| 定格 | | N·s、s、回数 | スラスタの部品の `rated_total_impulse`、`rated_firing_time`、`rated_firings` | 任意 |
| 最小インパルスビット | | N·s | `min_impulse_bit` | 表示だけ |

### 式

`propagated` のマヌーバでは日照やデューティなどの制約を反映した、公称の列の積分で得た噴射時間と推薬を使います。他の方式では ΔV のマージン込みの設計の列を使い、式 (1) で噴射時間を求めます。1 回の噴射は、`impulsive` または `finite_burn` のマヌーバの噴射 1 つで、`low_thrust` と `propagated` のマヌーバは連続した 1 回の噴射として数えます。スラスタのないマヌーバは、どのスラスタにも数えません。スラスタの噴射 $i$ について、推薬を $m_{\mathrm p,i}$、噴射時間を $t_{\mathrm b,i}$ とします。

```math
T=\sum_it_{\mathrm b,i},\qquad J=FT=\sum_im_{\mathrm p,i}v_\mathrm e,\qquad
\mathcal R=\frac{Q_\mathrm{rated}}{Q_\mathrm{used}}-1 .
\tag{15}
```

$J$ は総インパルス（N·s）、$T$ は累積の噴射時間（s）で、$Q$ は $J$、$T$、噴射回数のどれかを表します。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `thrusters[].total_impulse`、`firing_time`、`firings` | N·s、s、回数 | スラスタごとの使用量 |
| `*_margin`、`checks` | 1 | 余裕と判定 |
| `maneuvers`、定格の値、`min_impulse_bit` | | そのスラスタを使うマヌーバと定格 |

### 検査と判定

表示名は "Total impulse"、"Cumulative burn time"、"Number of burns" です。定格がなければ検査はなく、使用量が 0 なら余裕は定義されず、検査は合格です。

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `total_impulse`、`firing_time`、`firings` | $\mathcal R$ | $\mathcal R<0$ | $0\le\mathcal R<0.25$（`RATING_MARGIN_WARNING`） |

### 計算例

`EPT`（$F=0.0012$ N、$I_\mathrm{sp}=1200$ s）が両方のマヌーバで噴射します。設計の推薬は 0.06526086 kg です。

| 量 | 式 | 値 |
|---|---|---|
| $T$ | (15) | $0.06526086\times11767.98/0.0012=639\,990.38$ s（プログラムは 639 990.37892） |
| $J$ | (15) | $0.0012\times639\,990.38=767.98845$ N·s、噴射は 2 回 |
| $\mathcal R$（インパルス、定格 2500 N·s） | (15) | $2500/767.98845-1=2.25526$ |
| $\mathcal R$（時間、定格 $7.2\times10^6$ s） | (15) | $7.2\times10^6/639\,990.38-1=10.2502$ |
| $\mathcal R$（回数、定格 5000） | (15) | $5000/2-1=2499$、すべて合格 |

### 限界

推定は累積の値です。連続噴射の中のパルスは分けず、熱サイクルも評価しません。定格に対する余裕は寿命の予測ではありません。`min_impulse_bit` は表示だけです。

### 検証とソース

`propulsion/tests.rs::thruster_usage_against_ratings` が合計と余裕を確かめます。`propulsion/propagated_tests.rs::thruster_usage_uses_integrated_firing_time_and_propellant` は、日照中だけ噴射する軌道上昇で、積分した噴射時間と、推薬に排気速度を掛けたインパルスを確かめます。ソースは [thruster_usage.rs](../../../crates/lib/analysis/src/propulsion/thruster_usage.rs) と [sequence.rs](../../../crates/lib/analysis/src/propulsion/sequence.rs) です。

## propulsion.mass_properties 推薬を含む質量特性

### 何に答えるか

タンクに推薬を積んだとき（寿命初期、BOL）と、計画した推薬を使ったあと（寿命末期、EOL）の、質量、重心、慣性です。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 乾燥側の部品 | 質量、重心、慣性 (16) | BOL と EOL の質量、重心、慣性 | `tank_position` |
| タンクの積載量 | | 主慣性モーメントと主軸 | |
| タンクの位置 | | 重心の移動 `com_shift` | |
| 関節、可動範囲 | 可動範囲の走査 | 関節ごとの可動範囲にわたる範囲 | `joint_envelope_*` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 乾燥側の部品 | $m_i,\mathbf r_i,\mathbf I_i$ | kg、m、kg·m² | 有効な形態の部品の質量特性（`structure.mass_properties` と同じ） | 必須 |
| タンクの積載量 | | kg | `propulsion.propellant` の `tanks[].loaded` と `tanks[].remaining_propellant` | 計算する |
| タンクの位置 | $\mathbf r_\mathrm t$ | m | タンクの部品の重心 | 乾燥側の重心（警告つき） |

### 式

各タンクは積載量を、タンクの部品の重心にある点質量として持ちます。乾燥質量は `analysis.propulsion.dry_mass` ではなく、乾燥側の項目の部品の合計です。BOL では、各タンクが積載質量（`propulsion.propellant` の `tanks[].loaded`。書いた搭載量、または必要なマヌーバとアンロードの量）を持ちます。EOL では各タンクが残量（`tanks[].remaining_propellant`）を持ちます。搭載量を書かないときは、タンクの積載量に、残留をマヌーバの積載推薬で割った比 $m_\mathrm r/(m_\mathrm u+m_\mathrm r)$ を掛けた値です（マヌーバの推薬がなければ 0）。アンロードの積載量にも同じ比を掛けます。搭載量を書いたときは、搭載量からそのタンクが引かれた量を引いた値で、余りも含みます (15)。BOL と EOL のそれぞれで、積載量が正のタンクごとに点質量の項目 `<tank>:propellant` を足し、式 (16) を計算し直します。

項目 $i$（乾燥側の部品と推薬の点質量）について、総質量 $M$、重心 $\mathbf r_\mathrm{CM}$、偏差 $\mathbf d_i=\mathbf r_i-\mathbf r_\mathrm{CM}$、単位行列 $\mathbf 1$ とします。慣性テンソルは重心まわり（kg·m²）です。$\mathbf I_i$ は項目自身の慣性を機体座標系に回したものです（外形のある項目は箱の慣性、与えられたテンソル、点質量は 0）。

```math
M=\sum_im_i,\qquad
\mathbf r_\mathrm{CM}=\frac{\sum_im_i\mathbf r_i}{M},\qquad
\mathbf I=\sum_i\left[\mathbf I_i+m_i\left(\lVert\mathbf d_i\rVert^2\mathbf 1-\mathbf d_i\mathbf d_i^\mathsf T\right)\right].
\tag{16}
```

最後の項は平行軸の定理です。主慣性モーメントと主軸は対称テンソルの固有値分解で求め、重心の移動は BOL と EOL の重心の差のノルムです。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `dry`、`bol`、`eol` | kg、m、kg·m² | 総質量、重心、テンソル、主慣性モーメントと主軸 |
| `tanks[]` | kg、m | 推薬の点質量ごとの `bol`、`eol`、`position` |
| `com_shift` | m | BOL と EOL の重心の距離 |
| `joint_sweeps` | m、kg·m²、rad | `dry`、`bol`、`eol` のそれぞれで、関節ごとの可動範囲にわたる重心と主慣性モーメントの範囲（`structure.mass_properties` と同じ）。関節に動かされる部品の上のタンクは、推薬も一緒に動きます。それぞれに、主慣性モーメントの差が最大の標本 `largest_principal_spread` も載ります。関節が複数あれば、`dry_combination`、`bol_combination`、`eol_combination` に、関節を同時に動かした範囲が入ります（`structure.mass_properties` の `joint_combination`）。関節を持つ部品がなければ出力に出ません |

### 検査と判定

ここには質量特性の上限はありません。

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `tank_position` | — | — | タンクが質量特性の項目にない |
| `unloading_propellant` | — | — | RCS でのアンロードの推薬に計算できない分がある（`propulsion.propellant` の検査を参照）。積載量を書いていなければ、積載質量にその分が入っていない。`propellant_mass` を書いてあれば積載質量は決まっているが、寿命末期の残量を確かめられない |
| `joint_envelope_dry`、`_bol`、`_eol` | — | — | —（判定は `ok`。関節ごとの範囲、サンプル数、主慣性モーメントの最大の変化） |
| `joint_envelope_combined_dry`、`_bol`、`_eol` | — | — | —（関節が複数のとき、判定は `ok`。関節を同時に動かした結果と、組み合わせの刻み） |

### 計算例

デモの乾燥質量は 5.548 kg で、重心は $(1.2372,\,6.5762,\,-2.6671)$ mm です。`XE_TANK` は $(0,\,0.06,\,-0.09)$ m にあり、BOL で 0.06721868 kg、EOL で 0.00195783 kg を積みます（比は $0.0019578/0.0672187=0.029126=0.03/1.03$）。

| 量 | 式 | 値 |
|---|---|---|
| BOL の質量 | (16) | $5.548+0.06721868=5.61521868$ kg |
| BOL の $y$ | (16) | $(5.548\times0.0065762+0.06721868\times0.06)/5.61521868=0.0072157$ m |
| EOL の質量、$y$ | (16) | 5.549957826 kg、0.0065950 m |
| 移動 | | $\lVert\mathbf r_\mathrm{BOL}-\mathbf r_\mathrm{EOL}\rVert=0.001189512$ m |

プログラムはこれらの質量と $y$ の値を出力します。

### 限界

点質量のモデルは流体の分布、スロッシング、充填形状の変化を扱いません。タンク本体は乾燥側の項目に入っていて、タンクの推薬自身の慣性はありません。関節の範囲は `structure.mass_properties` と同じ関数が求めます（推薬の点質量を足し、タンクと一緒に動かします）。関節は 1 つずつ走査し、複数あれば組み合わせても探します。`fixed` の関節は書かれた角度で適用し、刻みの誤差もそちらに書いたとおりです。

### 検証とソース

`propulsion/mass_properties.rs::bol_and_eol_center_of_mass_by_hand` が、BOL と EOL の重心を手計算の式と比 0.03/1.03 で確かめ、`propulsion/tank_tests.rs::center_of_mass_with_two_tanks_at_different_positions` が 2 つのタンクを確かめます。ソースは [mass_properties.rs](../../../crates/lib/analysis/src/propulsion/mass_properties.rs) と[構造の質量特性](../../../crates/lib/analysis/src/structure/mass_properties.rs)です。

## 参考文献

- D. A. Vallado, *Fundamentals of Astrodynamics and Applications*, 4th ed., 2013（ビスビバ方程式と合成噴射 §6.3 と §6.4、Lambert の問題 Algorithm 58 と Example 7-5、惑星間遷移 §12.4）。
- H. D. Curtis, *Orbital Mechanics for Engineering Students*, 3rd ed., 2014（Algorithm 5.2、Examples 5.2 と 8.8、パッチドコニック §8.6 から §8.10）。
- T. N. Edelbaum, "Propulsion Requirements for Controllable Satellites", *ARS Journal* 31(8), 1961.
- H. M. Robbins, "An Analytical Study of the Impulsive Approximation", *AIAA Journal* 4(8), 1966.
