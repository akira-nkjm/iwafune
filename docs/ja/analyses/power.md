# 電源解析

電源解析は概念設計で次の4つの問いに答えます。各運用モードはどれだけの電力を使うか。太陽電池パネルは日照中と1周回を通じてどれだけ発電するか。電池は許容放電深度に収まるか。太陽電池アレイと電池はどれだけの大きさが必要か。

| ID | 目的 | 主な入力 | 主な出力 |
|---|---|---|---|
| `power.mode_load` | モードごとの平均負荷とピーク負荷 | 状態別電力、時間割合、員数、成長余裕 | モード・部品・グループ別の負荷 |
| `power.solar_sunlit` | 姿勢則ごとの日照中のパネル出力 | パネル、部品の箱、軌道、姿勢則 | パネル・モード別の BOL と EOL の電力 |
| `power.orbit_generation` | 蝕と半影を含む発電 | パネル、軌道、姿勢則、影のモデル | 発電の履歴、周回平均、蝕の長さ |
| `power.energy_balance` | 電池の充電状態とエネルギー余裕 | 発電、モード負荷、電池、運用の並び | 充電状態、放電深度、エネルギー余裕 |
| `power.sizing` | 必要なパネル面積と電池容量 | 最長の蝕、負荷、パネル、効率、ミッション期間 | 必要面積、必要容量、余裕 |
| `power.thrust_balance` | マヌーバの噴射中の電池収支 | 噴射モード、デューティ、日照中のみの指定、電池 | マヌーバごとの収支 |

解析は互いに積み上がっています。発電の数値はすべて 1 つのパネルモデルから出し、エネルギー収支の電池モデルをサイジングと噴射中の収支が再利用します。

```mermaid
flowchart LR
  SM["パネルモデル"] --> SS["power.solar_sunlit"]
  SM --> OG["power.orbit_generation"]
  SM --> EB["power.energy_balance"]
  ML["power.mode_load"] --> EB
  ML --> SZ["power.sizing"]
  ES["orbit.eclipse_season"] --> SZ
  EB --> SZ
  EB --> TB["power.thrust_balance"]
```

## 共通の前提

### 座標系と姿勢則

パネルの法線はそのパネルを持つ部品の座標系で与え、選択した形態が機体座標系に変換します。姿勢則は各サンプルでの機体座標系から慣性座標系（ECI）への回転を与えます。機体座標系での太陽方向 $\hat{\mathbf s}$ は、慣性系の太陽方向をこの回転で逆に戻したものです。

姿勢則は `analysis.aocs.law.<mode>` から読み、フェーズの `[law.<mode>]` があればそのモードについては設計側の指定を置き換えます。種類は次の 4 つです。

- `sun_pointing` は機体軸 `axis` を太陽に、副軸 `secondary` を軌道面法線に向けます（両者がほぼ平行なら速度方向を使います）。
- `nadir_pointing` は `axis` を中心天体の方向に、副軸 `along_track` を速度方向に向けます。
- `body_pointing` は `axis` を天体 `target` の方向（たとえば月周回機なら地球）に、副軸 `secondary` を速度方向に向けます。
- `inertial` は固定のクォータニオン `orientation` を保ちます。

主軸は厳密に、副軸はその条件のもとでできるだけ近づけます。副軸を近づける方向は `secondary_reference`（太陽、軌道面法線、速度方向、天体）で選べます。[AOCS: 姿勢則](aocs.md#姿勢則)を参照してください。ほかに指定がなければ、主軸は +Z、副軸は +X、慣性固定の回転は恒等回転です。モードを指定しておらず、設計に姿勢則がちょうど 1 つでもない場合は、姿勢則を不足入力として報告します。

### β角

太陽 β 角 $\beta$ は太陽方向と軌道面のなす符号付きの角度で、軌道面の単位法線 $\hat{\mathbf h}$ を使うと $\sin\beta=\hat{\mathbf h}\cdot\hat{\mathbf s}$ です。入射角 $\theta$ はパネル法線 $\hat{\mathbf n}$ と太陽のなす角で、$\cos\theta=\hat{\mathbf n}\cdot\hat{\mathbf s}$ です。

![パネルの入射角と太陽 β 角](../../assets/figures/power-incidence.svg)

*左はパネル法線と太陽のなす入射角 $\theta$、右は太陽と軌道面のなす β 角です。*

解析ケースでは `beta` を指定できます。指定すると、軌道の元期でその β 角になるように昇交点赤経を置き換えます。使えるのはケプラー要素で与えた軌道だけで、ほかの軌道の与え方では入力エラーで解析が止まります。

### 軌道のサンプリング

時系列の解析は基本格子 $0,\Delta t,2\Delta t,\dots$ の時刻で軌道をサンプリングし、最後のサンプルはちょうど解析期間の終わりに置きます。刻みは次の式です。

```math
\Delta t=\max\left(30\ \mathrm{s},\ T/200\right)
\tag{1}
```

$T$ は軌道周期（s）です。期間は $N$ 周で、$N$ はケースの `orbits`、なければ `analysis.power.orbits`、それもなければ 3 です（太陽を回る軌道では 1、0 は 1 として扱います）。周回を繰り返さない軌道は期間全体を解き、$T$ はその期間です。`power.solar_sunlit` は常に 1 周を使います。

### 照度と蝕

照度率 $\nu$ は中心天体と親の天体の照度率のうち小さいほうです。$\nu\ge0.5$ を日照中とします。時系列は基本格子に、幾何で求めた半影と本影の境界、半影の積分用の点、$\nu=0.5$ の両側の点を足します。短い本影にも内部のサンプルを置きます。蝕の区間は日陰側の境界サンプルから求め、平均とエネルギーの積分には実際のサンプル間隔を使います。

### 周回平均

周回平均は解析期間のうち回り切った周回を対象にし、その台形積分の和を合計時間で割った値です。回り切った周回がなければ、期間全体を平均し、出力に `span_fallback` の印を付けます。サービスはこれを `span` の警告にしますが、周回を繰り返さない軌道では `ok` の通知にとどめます。

### 符号

発電と負荷は W 単位の大きさで表します。正味のバス電力は発電から負荷を引いた値です。電池モデルでは正味電力が正なら充電、負なら放電です。

## power.mode_load モード別消費電力

### 何に答えるか

各モードが日照中と蝕中に平均でどれだけの電力を使うか、また状態ごとのピークを足し合わせた値はいくらかに答えます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 状態別電力、時間割合 | 部品の平均電力 (2) | 平均負荷 $P_\mathrm{mode}$ | — |
| 台数、予備機 | 成長余裕込みの和 (2) | 成長余裕込みの負荷 $P_\mathrm{g}$ | |
| 成長余裕 | ピークの上限 (3) | ピーク $P_\mathrm{peak}$ | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 1 台の状態別電力 | $p_{is}$ | W | 部品の属性 `power`、状態ごと | 時間割合が正の状態には必須 |
| 状態の時間割合 | $f_{is}$ | 1 | `modes/<ID>.toml` の `state`、`duty`、任意の `[eclipse]` | 基本状態が残りを取る |
| 状態ごとの台数 | $n_{is}$ | 1 | 部品の `count`、`redundancy`、モードの `active`、`spare_state` | `count` は 1、全台稼働 |
| 成長余裕 | $g_i$ | 1（% で表示） | 部品の `maturity` を `budget/policy.toml` の `[growth]` で引く | 0 |

型付きの入力に `default_growth_margin`（既定 0）もあり、部品に余裕が書かれていないときに使います。

### 式

モードは各部品に基本状態を割り当て、`duty` の表でほかの状態の時間割合を与えます。基本状態は残りの時間を取り、時間の中での順序は扱わないので、結果は時間平均です。割当のない部品や、使う状態の電力値がない部品は 0 W として数えず、合計から外して報告します。

**平均負荷と成長余裕。** 部品 $i$ の状態の一覧は、稼働機 $a_i$ 台について $n_{is}=a_i$ の duty の状態と基本状態、予備機について $f_{is}=1$、$n_{is}=N_i-a_i$ の予備状態からなります。基本状態の割合は $f_{i,\mathrm{base}}=\max\left(0,\,1-\sum f_{is}\right)$ です。コールド予備は `off`、ウォーム予備はモードの `spare_state`（なければ部品の状態の語彙にある `standby`、`idle` のうち最初に見つかったもの）です。予備機は常に負荷に加わります。

```math
\bar P_i=\sum_s f_{is}\,n_{is}\,p_{is},\qquad
P_\mathrm{mode}=\sum_i \bar P_i,\qquad
P_\mathrm{g}=\sum_i (1+g_i)\,\bar P_i
\tag{2}
```

単位はいずれも W で、$\bar P_i$ は部品の平均、$P_\mathrm{mode}$ は部品の合計、$P_\mathrm{g}$ は成長余裕込みの合計です。`[eclipse]` の表はそこに書いた部品の割当全体を蝕のあいだだけ置き換え、蝕中の合計のために式 (2) をもう一度計算します。ピークとグループの合計は常に日照中の割当で求めます。

**ピーク。** 各部品について、$f_{is}>0$ の状態のうち稼働機の電力が最大のものに予備機の電力を足します。

```math
P_\mathrm{peak}=\sum_i (1+g_i)\left(\max_{s:\,f_{is}>0}\,a_i\,p_{is}\;+\;(N_i-a_i)\,p_{i,\mathrm{spare}}\right)
\tag{3}
```

式 (3) はすべての部品が同じ瞬間に最大の状態にあると仮定します。これは上限の見積もりであり、予測ではありません。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `total`、`total_with_growth` | W | 日照中の平均負荷（成長余裕なしと込み） |
| `total_eclipse`、`total_eclipse_with_growth` | W | 蝕中の平均負荷 |
| `peak_with_growth` | W | 部品のピークの合計 (3) |
| `parts[]`、`groups[]` | W | 部品ごとの状態、割合、電力、平均、成長余裕、予備機の電力。グループごとの合計と成長余裕込みの合計 |
| `unassigned`、`missing_power` | — | 合計から外した部品 |

### 検査と判定

判定の基準は適用しません。警告のキー `unassigned`、`missing_value`、`unknown_part` が合計の不完全さを示します。状態の一覧が矛盾する場合（0〜1 を外れた割合、`count` を超える `active` など）は入力エラーです。配分との比較は[電力バジェット](budgets.md)で判定します。

### 計算例

デモのモード `DOWNLINK` には `[eclipse]` の表がないので、日照中と蝕中の負荷は等しくなります。次の部品が電力を使います（残りは `off` で 0 W です）。

| 量 | 式 | 値 |
|---|---|---|
| `STX`: `tx` 1、9.5 W、$g=0.10$ | (2) | $\bar P=9.5$ W、成長余裕込み 10.45 W |
| `UHF_TRX`: `rx` 0.9（0.45 W）、`tx` 0.1（3.8 W）、$g=0.05$ | (2) | $0.9\times0.45+0.1\times3.8=0.785$ W、成長余裕込み 0.82425 W |
| `HTR_CAM`: `off` 0.8（0 W）、`on` 0.2（7 W）、$g=0.05$ | (2) | $\bar P=1.4$ W、成長余裕込み 1.47 W |
| 電力を使う 10 部品（残りは `GPS` 0.9、`HTR_BAT` 0.3、`OBC` 0.65、`PCDU` 0.35、`RW` 3 台で各 0.6、`SS` 4 台で各 0.13、`STT` 1.1） | (2) | $P_\mathrm{mode}=17.305$ W、$P_\mathrm{g}=18.72275$ W |
| ピーク: ヒーターの `on`（3 W と 7 W）と `UHF_TRX` の `tx`（3.8 W）に成長余裕を掛けて 3.15、7.35、3.99 W。ほかの部品は状態が 1 つ | (3) | 30.6035 W |

### 限界

- duty の割合は周回の中での時刻を与えません。ピークの合計はすべての部品のピークが重なると仮定しています。
- 蝕に依存する負荷は `[eclipse]` による置き換えでしか表せません。
- 結果は成長余裕とケースの値の側のほかに不確かさを持ちません。

### 検証とソース

`mode_load/tests.rs` は手計算の和と、duty の配分と成長余裕（`duty_and_growth_by_hand`）、コールド予備とウォーム予備、蝕中の置き換え、値のない部品を 0 とせず報告する規則を照合します。ソースは [mode_load.rs](../../../crates/lib/analysis/src/power/mode_load.rs)、[modes.rs](../../../crates/lib/analysis/src/modes.rs)（状態、予備機、duty）、[power.rs](../../../crates/app/projection/src/power.rs) です。

## power.solar_sunlit 日照時の発電

### 何に答えるか

姿勢則ごとに、衛星が日照中のあいだ、各太陽電池パネルがバスに届ける電力に答えます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| パネル面積、効率 | 日射強度 (4) | パネル電力 $P_i$（BOL、EOL） | — |
| 太陽距離、太陽方向 | 日照割合 (5) | アレイの日照中の平均電力 | |
| 部品の箱 | パネル電力 (6) | 日照割合 $f_{\mathrm{lit},i}$ | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| パネル面積 | $A_i$ | m² | `solar_panel` の `area` に `count` を掛けた値 | 必須 |
| パネル法線 | $\hat{\mathbf n}_i$ | 1 | `normal`（部品座標）を機体座標に変換 | 必須 |
| セル効率、実装率、EOL 係数 | $\eta_i,k_i,\ell_i$ | 1（% で表示） | `cell_efficiency`、`packing_factor`、`eol_factor` | 必須、1、1 |
| バスへの変換効率 | $\eta_\mathrm{bus}$ | 1（% で表示） | `analysis.power.conversion_efficiency` | 1 |
| 日射強度 | $S$ | W/m² | 太陽定数を各サンプルの太陽距離で換算 | 距離が不明なら 1 au で 1361 |
| 太陽方向 | $\hat{\mathbf s}$ | 1 | 各モードの軌道と姿勢則から、機体座標系で | 必須 |
| 部品の箱 | — | m | 部品の `size`、形態による配置 | 箱があれば遮蔽を有効にする |
| パネルの関節 | $\mathbf a,\mathbf t,\theta$ | 1、rad | パネルの部品、または取付の連鎖の祖先の `[joint]`。軸と方向は有効な形態の機体座標系で（[model.md §7.12](../model.md)） | なし（パネルは動かない） |

`analysis.power.shadowing = false` で遮蔽を切ります。型付きの入力では軌道の代わりに固定の `solar_flux` や機体座標系の太陽方向 1 つを渡せます。

### 式

各パネルは片面の平板で、セル温度は影響しません。EOL は BOL に係数 $\ell_i$ を掛けただけです。この解析はすべてのサンプルで全日照（$\nu=1$）とし、姿勢だけが結果を変えるようにします。平均は日照中のサンプル（$\nu\ge0.5$）だけで、台形則により、蝕の境界を足した格子で 1 周分について取ります。蝕は `power.orbit_generation` が扱います。

**日射強度。** 1 au の距離 $d_0$ での太陽定数 $S_0=1361$ W/m² から求めます。

```math
S=S_0\left(\frac{d_0}{d}\right)^{2}
\tag{4}
```

**部品の影。** 太陽は平行光線の点光源、各部品は不透明な箱とします。箱の影は、面の平面より上にある部分の点を光線に沿って平面に射影した凸包を、面で切り取ったものです（[lit.rs](../../../crates/lib/analysis/src/structure/external_geometry/lit.rs) を参照してください）。$A_\mathrm{dark}$ をすべての凸包の和集合の面積、$A_\mathrm{face}$ を面の面積とします。

```math
f_{\mathrm{lit},i}=1-\frac{A_\mathrm{dark}}{A_\mathrm{face}}
\tag{5}
```

![部品の箱がパネル面に落とす影](../../assets/figures/power-shadow.svg)

*面より高い箱の輪郭は光線に沿ってずれます。ずれた輪郭の和集合が面上の箱の接地面を含めて暗い面積です。*

箱が影を落とすのは面の平面より $10^{-4}$ m を超えて高い部分だけです。面と同じ高さに並ぶ箱とパネル自身の箱は影を落とさず、面に取り付けた部品はその下の面積を暗くします。セル面はパネルの部品自身の箱の面のうち、書かれた法線に合うもの（余弦が 0.999 以上）です。どの箱の面にも合わない面は影なしとして扱い、`shadowing.unshadowed` に載せます。

**関節（動くパネル）。** パネルの部品か、取付の連鎖の祖先に `[joint]` があると、パネルは関節の軸のまわりに回ります。各サンプルの法線は、書かれた法線を関節の角度 $\theta$（機体座標の単位軸 $\mathbf a$ まわりの右手系の回転）で回したものです。$\theta$ は同じサンプルの太陽方向が決めます。`sun_tracking` の関節で、太陽に向ける方向を $\mathbf t$ とすると、2 つを軸に垂直な面へ射影して（$\mathbf t_\perp=\mathbf t-(\mathbf t\cdot\mathbf a)\mathbf a$、$\mathbf s_\perp=\hat{\mathbf s}-(\hat{\mathbf s}\cdot\mathbf a)\mathbf a$）、次のようになります。

```math
\theta=\operatorname{atan2}\!\big(\mathbf a\cdot(\mathbf t_\perp\times\mathbf s_\perp),\ \mathbf t_\perp\cdot\mathbf s_\perp\big),\qquad
\hat{\mathbf n}_i(t)=R(\mathbf a,\theta)\,\hat{\mathbf n}_{i,0}
\tag{6a}
```

動ける範囲 `range` があれば、$\theta$ は $[\theta_{\min},\theta_{\max}]$ の中でこの理想の角度に最も近い角度です。近さは折り返して測ります（1 周ぶん違う同じ向きの角度が範囲に入ればそれを使い、入らなければ近いほうの端、同じ近さなら下の端）。太陽が軸の方向にあるとき（単位ベクトルで $\mathbf s_\perp$ か $\mathbf t_\perp$ が $10^{-9}$ より短いとき）は角度が決まらないので、1 つ前のサンプルの角度を保ちます（最初のサンプルは 0 を範囲に収めた角度）。蝕の間も幾何のとおりに角度を追います。`fixed` の関節は $\theta$ = `angle` です。(6) の $\hat{\mathbf n}_i$ はこの動いた法線です。追尾するパネルで残る入射は、太陽の回転面からの外れ $\varepsilon$ だけで、$\mathbf t$ がパネルの法線なら $\cos\theta_i=\cos\varepsilon=\sqrt{1-(\hat{\mathbf s}\cdot\mathbf a)^2}$ です。

**パネル電力。** バス側の電力（W）です。BOL では $\ell_i=1$、この解析では $\nu=1$ です（掠める光と裏面は $f_\mathrm{lit}=0$ とします）。

```math
P_i=S\,A_i\,\eta_i\,k_i\,\ell_i\,\eta_\mathrm{bus}\;\max\left(0,\cos\theta_i\right)\,\nu\,f_{\mathrm{lit},i},\qquad \cos\theta_i=\hat{\mathbf n}_i\cdot\hat{\mathbf s}
\tag{6}
```

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `cases[].bol`、`eol` | W | アレイの日照中の平均電力（BOL と EOL） |
| `cases[].eol_min`、`eol_max` | W | 日照中のサンプルでの EOL 電力の最小と最大 |
| `cases[].panels[]` | W、rad | パネルごとの BOL と EOL の平均電力、`mean_sun_angle`（関節のあるパネルは動いた法線との角） |
| `joint_angles[]` | rad | ケース（`case`）と関節を持つ部品（`joint_angles[]`）ごとの、使った日照中のサンプルでの関節の角度の最小と最大。関節が無ければ出ません |
| そのほかの出力 | — | `sunlit_samples` と `shadowing` の統計（パネルごとの日照割合、影を落とす部品） |

### 検査と判定

判定の基準は適用しません。法線がゼロベクトル、パネル ID の重複、0〜1 を外れた効率や係数、負の面積は入力エラーで、零の軸・零か無い `track`・`min >= max` の範囲・範囲の外の固定角を持つ関節も入力エラーです。

パネルに関節があるときは、`checks` に `joint_pose` が載ります。入射は関節に従いますが、部品どうしの影は書かれた姿勢で計算し（影を適用しているときは判定 `warning`、そうでなければ `ok`）、電源の解析の外はすべて書かれた姿勢のままです（姿勢系の解析は、代わりに関節の可動範囲での最悪値を使います。[aocs.md](aocs.md) を参照）。`power.orbit_generation`・`power.energy_balance`・`power.sizing`・`power.thrust_balance` も同じ検査を載せます。

### 計算例

デモのケース `NOMINAL` は +X 軸を太陽に向けます。軌道の元期は 2027-04-01（$d=0.99904$ au）、$\eta=0.295$、バスへの変換効率は 0.9、EOL 係数は 0.88 です。

| 量 | 式 | 値 |
|---|---|---|
| $S=1361/0.99904^2$ | (4) | 1363.63 W/m² |
| `CELL_MOD_1`（$A=0.01509$ m²、$k=1$、$\cos\theta=1$）: $1363.63\times0.01509\times0.295\times0.9$ | (6) | BOL 5.4632 W（出力 5.463227）、EOL 4.8076 W |
| `SP_PX` の日照割合（$A=0.0827$ m²、$k=0.73$、センサの箱 0.03 m × 0.03 m、面 $0.226\times0.366=0.082716$ m²） | (5) | $1-0.0009/0.082716=0.989119$ |
| `SP_PX` の電力: $1363.63\times0.0827\times0.295\times0.73\times0.9\times0.989119$ | (6) | 21.619 W（出力 21.619074） |
| アレイ: 4 つのモジュールと `SP_PX` | (6) | BOL 43.471975 W、EOL 38.255338 W（サンプルした EOL は 38.2521〜38.2572 W） |
| ナディア指向の姿勢則（`MISSION`、`DOWNLINK`）での日照中の平均電力（BOL） | (6) | 19.30 W（機体座標系での太陽方向が回るため） |

### 限界

- 遮蔽は日照面積に比例して電力を減らします。セル単位の部分的な影響、バイパスダイオード、ミスマッチ、反射光、効率の温度依存は含みません。
- 太陽は点なので、部品の影に半影はありません。
- 太陽が掠める向きの結果は、面の一致判定 0.999 と許容 $10^{-4}$ m に敏感です。
- 関節。太陽電池の面ごとに関節は 1 つだけです（1 つの連鎖に 2 つあるときは不足の入力）。部品どうしの影は、動いたパネルではなく書かれた姿勢で計算し、関節のあるパネルの日照割合は書かれた面のものです。熱、コーン検査、干渉も書かれた姿勢のままです（質量特性は結果を書かれた姿勢のままにして、関節の可動範囲にわたる範囲を足します。`structure.mass_properties` を参照。姿勢系の解析の姿勢変更の時間と擾乱トルクは、その範囲から最悪値を取ります。`docs/ja/analyses/aocs.md` を参照）。関節は理想で、回転速度、駆動の電力、ステップ動作は扱わず、各サンプルで理想の角度にあるとします。

### 検証とソース

`solar.rs` は 1 m² のパネルの垂直入射（1 m² × 0.3 × 1361 W/m² = 408.3 W、EOL は 326.64 W）と 60° での余弦則を検証します。ソースは [solar_sunlit.rs](../../../crates/lib/analysis/src/power/solar_sunlit.rs)、[solar.rs](../../../crates/lib/analysis/src/power/solar.rs)（パネルモデル）です。

## power.orbit_generation 軌道上の発電

### 何に答えるか

蝕と半影を含めて、アレイが 1 周回のあいだにどれだけ発電するか、最長の蝕がどれだけ続くかに答えます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| パネル、姿勢則 | 角半径 (7) | 周回平均 $\bar P$（BOL、EOL） | — |
| 軌道、期間、β 角 | 照度率 $\nu$ (8)、(9) | 1 周の発電量 $E_\mathrm{orbit}$ | |
| 影のモデル、寿命 | 周回平均 (10) | 最長の蝕、日照割合 | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| アレイ | — | — | `power.solar_sunlit` と同じパネルの入力 | 同じ既定値 |
| 軌道と期間 | $T$ | s | ケースの軌道、`orbits` | 3 周。軌道は必須 |
| 姿勢則 | — | — | ケースのモードの `analysis.aocs.law.<mode>` | 必須 |
| β 角 | $\beta$ | rad | ケースの `beta` | 軌道の記述どおり |
| 影のモデル | — | — | 型付きの入力 | 円錐影 |
| 寿命 | — | — | 型付きの入力 | 主な時系列は EOL |

### 式

中心天体は太陽光をさえぎります。衛星から見ると、太陽は角半径 $a$ の円盤、中心天体は角半径 $b$ の円盤に見え、照度率 $\nu$ は太陽円盤のうち中心天体に覆われない部分の割合です。この円錐影のモデルが既定で、半影を扱います。型付きの入力では円筒影（内側で $\nu=0$、外側で 1）も選べますが、設計データから作る入力は常に円錐影を使います。軌道に別の影を作る天体が定義されていれば、$\nu$ は 2 つの係数の小さいほうで（衛星を中心天体とする軌道ではその親の天体で、月周回機は月食の間、数時間にわたって太陽を地球に隠されます。見るにはケースの `epoch` を蝕の中に置き、蝕の一覧は `orbit.eclipse_season` にあります）、太陽を回る軌道に影はありません。$\nu$ は式 (6) の入射に掛かり、部品の影の日照割合 $f_\mathrm{lit}$ がさらに掛かります。

![見かけの円盤と照度率](../../assets/figures/power-eclipse-disks.svg)

*照度率 $\nu$ は太陽円盤のうち覆われない部分の割合に等しくなります。$c\le b-a$ で 0、$c\ge a+b$ で 1、その間で変化します。*

**照度率。** パネル電力はサンプルごとの $\nu$ を使った式 (6) です。衛星から見た角半径は次の式です。

```math
a=\arcsin\frac{R_\odot}{d_\odot},\qquad b=\arcsin\frac{R_\mathrm{b}}{d_\mathrm{b}}
\tag{7}
```

$R_\odot=6.957\times10^{8}$ m、$R_\mathrm{b}$ は天体の半径（地球は $6\,378\,137$ m）、$d_\odot$ と $d_\mathrm{b}$ は太陽と天体の中心までの距離（m）です。$c$ を 2 つの方向のなす角、$A_\cap$ を 2 つの円盤の重なり面積とすると、次のとおりです。

```math
\nu=\begin{cases}
0 & d_\mathrm{b}\le R_\mathrm{b}\ \text{or}\ c\le b-a\\
1-\dfrac{b^{2}}{a^{2}} & c\le a-b\\
1 & c\ge a+b\\
1-\dfrac{A_\cap}{\pi a^{2}} & \text{otherwise}
\end{cases}
\tag{8}
```

$c\le a-b$ の場合（金環の幾何）は、天体が太陽より小さく見えるときにだけ起こります。重なり面積は次の式です（Montenbruck と Gill、2000、3.4.2 節）。

```math
A_\cap=a^{2}\arccos\frac{c^{2}+a^{2}-b^{2}}{2ca}+b^{2}\arccos\frac{c^{2}+b^{2}-a^{2}}{2cb}-\frac12\sqrt{(-c+a+b)(c+a-b)(c-a+b)(c+a+b)}
\tag{9}
```

**周回平均。** アレイの電力は $P_\mathrm{gen}(t)=\sum_i P_i(t)$ で、式 (1) の刻みで BOL と EOL について求めます。周回平均 $\bar P$ は共通の前提に従います。$T$ を周期（周回を繰り返さない軌道では期間）、$m$ を日照中のサンプルで 1、それ以外で 0 とすると、次のとおりです。

```math
E_\mathrm{orbit}=\bar P\,T,\qquad
\bar P_\mathrm{sun}=\frac{\int P_\mathrm{gen}\,m\,dt}{\int m\,dt}
\tag{10}
```

ピークは全サンプルでの $\max_t P_\mathrm{gen}$ です。$\nu<0.5$ から蝕の区間を求め、最長の区間、回り切った周回の日照割合、平均に占める各パネルの割合を報告します。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `orbit_average`、`orbit_average_bol`、`orbit_average_eol` | W | 選んだ寿命、BOL、EOL の周回平均発電 |
| `sunlit_average`、`peak` | W | 日照中のサンプルの平均発電と、全サンプルでの最大 |
| `energy_per_orbit`、`period` | J、s | 選んだ寿命での $\bar P\,T$ と周期 |
| `sunlit_fraction`、`complete_orbits` | 1 | 日照時間の割合と、回り切った周回の数 |
| `max_eclipse_duration`、`eclipses` | s | 最長の蝕とすべての区間 |
| `panels[]` | W、1 | パネルごとの周回平均と割合 |
| `series` | s、W、1 | `generation`、`sunlit`、パネルごとの `panel:<id>` |
| `shadowing` | 1 | 部品の影を適用したときの、パネルの日照割合の統計 |
| `joint_angles[]`、`series` の `joint:<部品>` | rad | 関節を持つ部品ごとの、全サンプルでの関節の角度の最小・最大と時系列。関節が無ければ出ません |
| `condition` | —、rad | 時系列を計算した日付（軌道の元期）と β 角、ケースが β 角を指定したか（`beta_imposed`） |

### 検査と判定

発電に判定の基準は適用しません。解析期間が 1 周より短く、平均が期間全体にわたるときは、サービスが `span` の警告を付けます。関節のあるパネルがあれば `checks` に `joint_pose` が載ります（`power.solar_sunlit` を参照）。`checks` には情報 `condition` が必ず載り、数値がどの日付・β 角のものかを知らせます。ケースを選ばない実行は軌道の元期の日付と、その日の軌道の β 角を使い、β 角を持つケースはその β 角を使います。季節（ほかの日付、ほかの β 角）はここでは走査しません。走査するのは `power.sizing` です。

### 計算例

既定のデモのケースは $\beta=60°$、15 周、刻み 30 s で、姿勢は +Z をナディアに向けるナディア指向です。軌道は $a=6\,928\,137$ m で、$h=550$ km、$T=5738.9928$ s です。

| 量 | 式 | 値 |
|---|---|---|
| 円筒影の蝕の割合: $\arccos(2.7052\times10^{6}/3.4641\times10^{6})/\pi$（$\sqrt{h^2+2R_Eh}=2.7052\times10^{6}$ m、$a\cos\beta=3.4641\times10^{6}$ m） | — | $\arccos(0.78095)/\pi=0.21474$、$0.21474\times5738.99=1232$ s |
| サンプル上の最長の蝕 | (8) | 1240.04 s（円錐影の照度率 0.5 の境界。円筒影の手計算は太陽を固定） |
| 周回平均 | (10) | EOL 27.0532418 W、BOL 30.7423 W（比は共通の EOL 係数 0.88） |
| $E_\mathrm{orbit}=27.0532418\times5738.992815$ | (10) | 155 258.36 J（`energy_per_orbit` と等しい） |
| 日照割合、日照中の平均発電、ピーク | (10) | 0.78441、34.448 W、36.853 W |

**追尾するパドル（関節のテストの手計算）。** ナディア指向（+Z がナディア、+X が速度方向）の円軌道の機体では、+Y が軌道面の法線で、太陽の機体座標の Y 成分は 1 周のあいだ一定で $\hat{\mathbf s}\cdot\hat{\mathbf y}=-\sin\beta$ です。残りは軌道面の中で 1 周に 1 回転します。天頂（$-Z$）を向くパネルを、軸 $+Y$・`track` $-Z$ の `sun_tracking` 関節に載せると、法線が太陽の軌道面内の成分に重なり、日照中のすべてのサンプルで $\cos\theta_i=\cos\beta$（6a）です。$\beta=0$ の日照中の平均は $\Phi A\eta=1361\times1\times0.3=408.3$ W（プログラムは 408.29999980 W。テストの 2 周で太陽は軌道面から $0.0031°$ 以内にあり、そのぶん $\cos0.0031°$ だけ小さくなります）、$\beta=30°$ では $408.3\cos30°=353.6$ W です（サンプルごとに $\sqrt{1-(\hat{\mathbf s}\cdot\hat{\mathbf y})^2}$ と照合しました）。同じパネルを天頂に固定すると、$\cos\theta=\max(0,\cos\psi)$（$\psi$ は天頂と太陽のなす角で、$\beta=0$ では太陽は軌道面の中）です。円筒影は $\psi=\pi$ を中心に半幅 $\varepsilon=\arcsin(R_E/r)$ なので日照は $|\psi|<\pi-\varepsilon$ で、$\int_{-\pi/2}^{\pi/2}\cos\psi\,d\psi=2$ から日照中の平均は $\Phi A\eta/(\pi-\varepsilon)=408.3/(\pi-1.18715)=208.9$ W です（テストでは台形則による時間平均とこの値を比べます）。ここでは追尾が固定の $\pi-\varepsilon=1.954$ 倍の発電になります。

### 限界

- 蝕の境界は幾何で詰めます。発電のピークや姿勢の変化の分解能はサンプルの間隔に依存します。
- 大気、アルベドの入力、地球からの反射光は、パネルに当たりません。外している量の大きさは、デモの 550 km の軌道（ナディアを向く面で $F_{\mathrm{body}}=0.8475$、アルベド 0.30、$\beta=0°$）で次のとおりです。地球を向く面は、太陽直下点で $1361\cdot0.30\cdot0.8475=346$ W/m²（直達の 25 %）、軌道平均で約 110 W/m²（1361 W/m² の 8 %）を受けますが、セルが変換する可視光だけが効き、そのような面は裏面かボディ実装のセルです。太陽を向くパネルはほとんど受けません。地球が見え始めるのは太陽が直下点から約 23° 以上離れたときで、形態係数も小さく、軌道平均は約 3.5 W/m²（1361 W/m² の 0.26 %。日照中の平均で 5.6 W/m²、最大 18 W/m²）です。追尾や太陽指向のアレイでは 1 % に満たず、地球を向いた固定のセルでだけ大きくなります。
- アルベドの項を任意で足すなら、中心天体のアルベドと、熱解析と同じ形態係数・太陽角の規則（`sat_astro::illumination` の `body_view_factor` と直下点の太陽角の余弦）、セルの反射光への分光感度（地球の反射光は太陽より赤い）、両面やボディ実装のパネルのセル側の入射が要ります。アルベドの値は熱条件の入力（`analysis.thermal.case.<id>.albedo`）なので、電源の解析がその値を読むか、専用の入力を持つ必要があります。これは別の変更で決めることにし、電源の結果にはいまは含めていません。
- 解析期間が 1 周より短いときの `energy_per_orbit` は、期間の平均を 1 周に外挿した値です。
- 関節は `power.solar_sunlit` の限界を参照してください。関節の角度は蝕を含む全サンプルで報告します。

### 検証とソース

`orbit_generation.rs` は人工的な発電履歴の手計算の和と、太陽指向の低軌道での円筒影の蝕の割合との 1 % 以内の一致（`sun_pointing_leo_against_cylindrical_eclipse_formula`）を検証します。`crates/lib/astro/src/shadow.rs` のテストは 2 つの影モデルを検証します。ソースは [orbit_generation.rs](../../../crates/lib/analysis/src/power/orbit_generation.rs)、[shadow.rs](../../../crates/lib/astro/src/shadow.rs)、[orbit.rs](../../../crates/lib/analysis/src/spec/orbit.rs)（平均）です。

## power.energy_balance エネルギー収支と DoD

### 何に答えるか

各運用モードと計画したモードの並びについて、電池が許容放電深度（DoD）に収まるか、各周回が取り出した以上のエネルギーを戻すかに答えます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 発電、モード負荷 | 正味電力と変化率 (11) | 充電状態 $s_k$、$D_\mathrm{max}$ | `dod` |
| 電池 $C$、$\eta$、$s_0$ | 蓄積エネルギー (12) | エネルギー余裕 $M$ | `energy_balance` |
| 許容 DoD $D_\mathrm{lim}$ | 1 周あたりの余裕 (13) | 充電と放電のピーク電力 | `depleted` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 発電、負荷 | $P_\mathrm{gen},P_\mathrm{load}$ | W | モードの姿勢則での `power.orbit_generation`（EOL）、成長余裕込みの `power.mode_load`（日照中と蝕中） | そこと同じ |
| 容量、電圧 | $C,V$ | J、V | `battery` の `capacity` に `count` を掛けた値（部品は加算）、`voltage` | 必須 |
| 効率、初期の充電状態 | $\eta_\mathrm{ch},\eta_\mathrm{dis},s_0$ | 1（% で表示） | `charge_efficiency`、`discharge_efficiency`、`analysis.power.initial_soc` | 1 |
| 許容 DoD | $D_\mathrm{lim}$ | 1（% で表示） | `power.energy_balance` の `dod` で検証する `at_most` の要求 | 必須 |
| 充電電力の上限 | $P_\mathrm{lim}$ | W | 型付きの入力 `max_charge_power` | 上限なし |

そのほかの入力は次のとおりです。`analysis.power.base_mode`（なければ並びの最初のモード）、`analysis.power.active_sequence`、`[[sequence]]`、`[sequences.<name>]`（`anchor` を持つ）、モードの `max_duration`、`when`、`start`、型付きの `load_growth`（既定は成長余裕を含める）です。

### 式

電池は 1 つの集中電池として扱います。容量と充電電力の上限は加算し、ほかの値は先頭の電池から取ります（違うときは `battery_mismatch` の警告を付けます）。エネルギーは 0 から $C$ のあいだに保ちます（満充電の余りはシャントに捨て、空での不足分は供給できません）。負荷はモードの日照中または蝕中の平均負荷で、サンプルごとに $\nu\ge0.5$ で選びます。

**正味電力と変化率。** $p$ は正味のバス電力（W）、$\dot E$ は蓄積エネルギーの変化率（W）です。

```math
p=P_\mathrm{gen}-P_\mathrm{load},\qquad
\dot E=\begin{cases}
\eta_\mathrm{ch}\,\min(p,\,P_\mathrm{lim}) & p>0\\[2pt]
p/\eta_\mathrm{dis} & p\le0
\end{cases}
\tag{11}
```

![正味バス電力に対する蓄積エネルギーの変化率](../../assets/figures/power-battery-rate.svg)

*蓄積エネルギーの変化率は正味電力に対して区分的に線形です。0 の折れ点で 2 つの効率が切り替わります。*

**蓄積エネルギー。** サンプル間では正味電力を線形補間し、サンプル間隔ごとに 4 次ルンゲ・クッタを 1 刻み進めて積分します。刻みごとの、切る前のエネルギー増分を $\Delta E_k$ とします。

```math
E_0=s_0C,\qquad E_{k+1}=\operatorname{clamp}\left(E_k+\Delta E_k,\,0,\,C\right),\qquad s_k=\frac{E_k}{C},\qquad D_\mathrm{max}=1-\min\left(1,\ \min_k s_k\right)
\tag{12}
```

![1 周回での充電状態](../../assets/figures/power-soc.svg)

*電池は日照中に満充電で、蝕のあいだ一定の割合で放電し、蝕のあとで再充電します。最大 DoD は満充電の水準から最低の充電状態までの深さです。*

**エネルギー余裕。** 回り切った周回 $j$ が、サンプル $a_j$ から $b_j$ にわたるとき、切る前の増分を 1 周期 $T$ に換算します。$M$ は容量に依存せず、電池の効率を含みます。

```math
M_j=\frac{T}{t_{b_j}-t_{a_j}}\sum_{k=a_j}^{b_j-1}\Delta E_k,\qquad M=\min_j M_j
\tag{13}
```

**運用。** ケースの欄は連続の運用（モードを解析期間ずっと続ける）を表し、判定には `evaluation` に書かれた運用を使います。`max_duration` を持つモードは、基本のモードの上で 1 回だけその時間続けます。サンプルした開始（`start` と `when` で絞れます）のうち最悪のものから始め、DoD はその開始から測ります（`max_dod_from_start`）。並びは、起点（解析の始め、または蝕入りか蝕明けにアンカーのオフセットを足した時刻）からモードの区間を繰り返します。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `cases[]`、`sequence`、`by_max_duration` | — | 連続、並び、継続時間制限ありの評価 |
| `min_soc`、`final_soc`、`max_dod`、`max_eclipse_dod` | 1 | 最低と最終の充電状態、$D_\mathrm{max}$、1 回の蝕での最大の SOC の低下 |
| `energy_margin_per_orbit` | J | $M$ |
| `joint_angles[]`、`series` の `joint:<部品>` | rad | 関節のあるパネルについて、`timeline.attitude` の姿勢則のサンプルでの関節の角度の範囲と時系列（各ケースの時系列にも載ります）。関節が無ければ出ません |
| `condition` | —、rad | 収支を計算した日付（軌道の元期）と β 角、ケースが β 角を指定したか（`beta_imposed`） |
| そのほかの出力 | — | 周回平均（`orbit_average_generation`、`orbit_average_load`、`orbit_average_balance`）、充電と放電のピーク電力と電流、`orbits[]`、`series`（`generation`、`load`、`soc`、`charge_power`、`discharge_power`、`shunt_power`） |

### 検査と判定

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `dod` | $D_\mathrm{lim}/D_\mathrm{max}-1$（許容内なら 0 以上） | $D_\mathrm{max}>D_\mathrm{lim}+10^{-12}$ | — |
| `energy_balance` | J 単位の $M$ | $M<0$ | 解析期間に回り切った周回がない |
| `depleted` | — | サンプルで電池が空のまま正味電力が負 | — |

警告 `battery_mismatch`、`sequence_anchor`、`timing` も出ることがあります。情報 `condition` は必ず載り、実行した日付と β 角（ケースを選ばなければ軌道の元期と軌道の β 角、ケースがあればそのケースの β 角）を知らせます。評価するのは 1 つの日付と 1 つの β 角で、季節は走査しないためです。複数の季節の日を評価するのは `power.sizing` です。

### 計算例

デモの電池は $C=162\,000$ J、$s_0=0.90$、$\eta_\mathrm{ch}=0.95$、$\eta_\mathrm{dis}=0.97$、$D_\mathrm{lim}=0.30$ です。変更していない軌道では最初の 918.37 s が蝕で、最長の蝕は 2080.94 s です。`NOMINAL` の負荷は日照中も蝕中も 8.58985 W、日照中の発電は 38.253 W です。

| 量 | 式 | 値 |
|---|---|---|
| 蝕の刻み $\Delta E=-8.58985\times30/0.97$、日照中の 30 s の区間 $0.95\times(38.2533-8.58985)\times30$ | (11) | $-265.665$ J、845.41 J（全日照・本影での概算） |
| 最初の蝕を全て本影とした近似: $E=0.90\times162\,000-8.58985\times918.37/0.97$ | (12) | $s\simeq0.84980$（半影で発電するため `min_soc` は 0.8499734） |
| $D_\mathrm{max}=1-0.8499734$ | (12) | 0.1500266、0.30 を下回る。`dod` の余裕 $0.30/0.1500266-1=0.99965$ |
| 1 回の蝕（2080.94 s）での最大の低下: $8.58985\times2080.94/0.97/162\,000$ | (12) | 0.11375（`max_eclipse_dod` は 0.11340。半影の縁がわずかに電力を出すため） |
| 1 周あたりのエネルギー余裕（15 周のうち最小） | (13) | $M=84\,364.14$ J、検査に合格 |
| `DOWNLINK`（18.72275 W、ナディア指向）の `NOMINAL` の上での継続時間制限あり（`max_duration` 15 分）、最悪の開始 | (12)、(13) | $\min s=0.8285166$、$D_\mathrm{max}=0.1715$、$M=75\,213.0$ J、合格 |

連続の `DOWNLINK` では電池が空になるので、判定は継続時間制限ありの運用を使います。

### 限界

- モデルは集中したエネルギー貯蔵で、セルの動特性、温度の影響、容量の劣化、一定の効率を超えるコンバータの損失は含みません。
- 関節のあるパネルの発電は、収支が評価するどの姿勢則でも各サンプルで動いた法線を使い（`power.solar_sunlit`、式 6a）、出力に `joint_pose` が載ります。部品どうしの影は書かれた姿勢のままです。
- 蝕の出入りは幾何で詰めます。継続時間を制限した運用の開始候補はサンプル時刻で、積分は運用の開始と終了で分けます。
- duty の割合は平均として扱うので、モード内の短い大電力は見えません。

### 検証とソース

`battery.rs` は定常放電（満充電から 9.5 W を 600 s 引くと、$\eta_\mathrm{dis}=0.95$ を通して 6000 J 減る）と線形の変化を検証します。ソースは [energy_balance.rs](../../../crates/lib/analysis/src/power/energy_balance.rs)、[battery.rs](../../../crates/lib/analysis/src/power/battery.rs)（集中電池、RK4 の 1 刻み）です。

## power.sizing 電源サイジング

### 何に答えるか

ミッションで最も厳しい日のもとで、すべての運用モードを支えるには、太陽電池アレイと電池がどれだけの大きさが必要かに答えます。解析は、教科書 SMAD（Space Mission Analysis and Design）の形の閉じた式による最長の蝕での見積もりと、季節のいくつかの候補日（最長の蝕、β 角の両端、月周回なら親の天体が関わる最長の蝕）でエネルギー収支を使う時系列の見積もりを出します。アレイは面積が最も大きくなる日で、電池はエネルギーが最も大きくなる日で決め、判定では時系列を優先します。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 季節の候補日、軌道 | 単位面積あたりの発電 (14) | 必要面積 $A_\mathrm{req}$ | `sap_margin` |
| 負荷、効率 | SMAD の必要量 (15) | 必要容量 $C_\mathrm{req}$ | `battery_margin` |
| パネル、電池、寿命 | 時系列の側 (13) | 余裕（設計値 / 必要値） | `time_series` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 軌道、ミッション寿命、季節の刻み | $T$、$y$ | s、yr、s | 軌道、`input = "mission_duration"` の `at_least` の要求、`conditions.orbit.eclipse_season.step` | 期間は必須、1 d |
| パネル、電池、モード、姿勢則 | — | — | これまでの解析と同じ | 同じ規則 |
| 日照経路、蝕の経路、電池の効率 | $X_\mathrm{d},X_\mathrm{e},X_\mathrm{bat}$ | 1（% で表示） | `analysis.power.sizing.sunlit_efficiency`、`eclipse_efficiency`、`battery_efficiency` | `conversion_efficiency`、なければ 0.8、0.6、先頭の電池の放電効率 |
| 年あたりの劣化、固有の劣化 | $a_\mathrm{yr},k_\mathrm{inh}$ | 1/yr、1 | `analysis.power.sizing.annual_degradation`、`inherent_degradation` | 0、1 |
| 電池の組数 | $N_\mathrm{bat}$ | 1 | `analysis.power.sizing.battery_strings` | 1 |
| 太陽距離 | $d$ | m | `analysis.power.sizing.sun_distance` | 地球と月は 1 au、それ以外はミッション中の最大 |

そのほかの入力として、`analysis.power.sizing.bus_voltage` とパネルの属性 `cell_voltage`、`cell_current` を与えると、セルの数を出します。ケースに `mode` があればそのモードだけを、なければ全モード（時系列の側ではモードの並びも）を見積もります。

### 式

`orbit.eclipse_season` が、サンプルした各日の蝕（中心天体の影による本影と半影の合計、太陽は 1 周のあいだ固定）を測ります。その最長のものが SMAD の側の $t_\mathrm{e}$ を決め、日照時間は $t_\mathrm{d}=T-t_\mathrm{e}$ です。2 つの側とも成長余裕込みのモード負荷（日照中は $P_\mathrm{d}$、蝕中は $P_\mathrm{e}$）を使います。寿命 $y$ はミッション期間をユリウス年で表した値です。

**単位面積あたりの発電。** $k_\mathrm{life}=(1-a_\mathrm{yr})^{y}\,k_\mathrm{inh}$、垂直入射・EOL・バスへの変換前・見積もり用の日射強度でのパネル電力 $P_\mathrm{ref}$、パネルの面積 $A_\mathrm{des}$、入射係数 $k_\mathrm{inc}$（モードの日照中の平均発電を $P_\mathrm{ref}$ で割った値）を使います。

```math
\rho=\frac{P_\mathrm{ref}}{A_\mathrm{des}}\,k_\mathrm{life}\,k_\mathrm{inc}
\tag{14}
```

**SMAD の側。** 発電と負荷を一定とみなし、電池は $X_\mathrm{e}$ と $X_\mathrm{bat}$ を通して蝕中の負荷を支え、バスへの変換効率は $X_\mathrm{d}$ に置き換えます。必要発電、必要面積、電池の必要総容量は次のとおりです。

```math
P_\mathrm{req}=\frac{P_\mathrm{e}t_\mathrm{e}/X_\mathrm{e}+P_\mathrm{d}t_\mathrm{d}/X_\mathrm{d}}{t_\mathrm{d}},\qquad
A_\mathrm{req}=\frac{P_\mathrm{req}}{\rho},\qquad
C_\mathrm{req}=\frac{P_\mathrm{e}t_\mathrm{e}}{D_\mathrm{lim}\,X_\mathrm{bat}}
\tag{15}
```

面積と容量を決めるモードは値が最大のモードです（`area_mode`、`capacity_mode`）。

**季節の候補日。** 固定パネルの発電は日によって変わり、最長の蝕の日が最も厳しい日とは限らないので、時系列の側は季節の候補日（`EclipseSeasonOutput::candidates`。候補日の選び方の正本）ごとに動かします。複数の説明に当たる日は、その種類をすべて持つ 1 つの候補になります。

| 種類 | 日 | 理由 |
|---|---|---|
| `longest_eclipse` | 中心天体の蝕が最長の日（必ず先頭） | 電池を通るエネルギーが最大 |
| `beta_max`、`beta_min` | 符号つきの β 角が最大・最小の日 | 機体に固定したパネルは軌道面の両側で太陽の見え方が違うので、両端を別々に見る |
| `beta_abs_min` | $\lvert\beta\rvert$ が最小の日 | 太陽が軌道面の近くを通る（$\lvert\beta\rvert$ の最大は符号つきの両端のどちらか） |
| `parent_eclipse` | 親の天体が関わる最長の蝕の日（月周回の月食）。`parent_shadow` が見つけたときだけ | 数時間続き、電池を決める |

**時系列の側。** 候補日ごとに、その日付と β 角（軌道の元期と β 角を置き換え、期間・刻み・影のモデルと姿勢則はそのまま）で、モードごとの姿勢則（`analysis.aocs.law`）、関節、部品の影、継続時間に制限のある運用、並びを使ってエネルギー収支 (13) を動かします。入力は `power.energy_balance` と同じで、同じ射影で作ります。発電は試す面積と設計面積の比で拡大縮小します。サンプル日の候補での運用ごとの必要面積は、エネルギー余裕 $M$ が 0 以上になる最小の面積で、空にならない試験用の電池を使って二分法で求めます。必要面積は、運用と候補日のうち最大の値です。その面積での候補日ごとの必要容量は、切る前のエネルギー増分から閉じた形で求め（[series.rs](../../../crates/lib/analysis/src/power/sizing/series.rs) と `battery.rs` の `required_capacity` を参照してください）、必要容量は候補日と運用のうち最大の値です。2 つは別の日になることがあります。この側で判定できないときは、判定に SMAD を使い、`time_series` の警告を付けます。

親の天体が関わる蝕の候補日はアレイを決めません。蝕が複数周にわたるので閉じるべき 1 周の収支がなく、アレイはほかの日で決めます（蝕のあとの充電もその収支で賄えます）。決めるのは電池だけです。その時系列は蝕が始まる 1 周前から始め（始めは電池が満充電）、蝕とそのあとの 1 周を含む整数周回の期間（設定された期間より短くはしない）にするので、蝕の全体が時系列に入り、最深の放電が見つかります。β 角は最も近いサンプル日のものです。

セルの数は、直列が $\lceil V_\mathrm{bus}/V_\mathrm{cell}\rceil$、並列が $\lceil I_\mathrm{req}/(I_\mathrm{cell}\,k_\mathrm{EOL}\,k_\mathrm{life}\,k_\mathrm{inc})\rceil$ で、$I_\mathrm{req}=P_\mathrm{req}/V_\mathrm{bus}$ です。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `required_area`、`required_capacity`、`required_capacity_per_string` | m²、J、J | 必要な大きさ |
| `design_area`、`design_capacity` | m²、J | 搭載している大きさ |
| `sap_margin`、`battery_margin` | 1 | 設計値を必要値で割って 1 を引いた値 |
| `area_mode`、`capacity_mode`、`basis` | — | 決定した運用と基準（`time_series` か `smad`） |
| `time_series.candidates[]` | m²、J、s、rad | 評価した季節の日: `kinds`、`epoch`、`beta`、`eclipse_length`、時系列の `span`、その日の `required_area`（アレイを決めない日は無し）と `required_capacity` とそれぞれを決めた運用、アレイと電池を決めた日を示す `governs_area` / `governs_capacity`。`time_series.epoch` と `beta` は面積を決めた日です |
| そのほかの出力 | — | `smad`、`time_series`、`modes[]`、`sunlit_duration`、`eclipse_duration`、`longest`、`used`、`strings`、`shadowed`（`fune analyze power.sizing --json` を参照） |

### 検査と判定

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `sap_margin`、`battery_margin` | 設計値 / 必要値 − 1 | 負 | — |
| `mode_checks` | モードごとに同じ | 負 | — |
| `time_series` | — | — | SMAD の値を使った |
| `condition` | — | — | （情報）アレイを決めた日と電池を決めた日。日付、種類、蝕の長さ、β 角 |

0 以上なら合格で、必要値が 0 のときも合格です。ユーザーインターフェースでは KPI の名前は `Solar Cells margin` と `Battery margin` です。

### 計算例

ミッションは 1 年です。最長の蝕は 2027-06-02、$\beta=0.2817$ rad で、$t_\mathrm{e}=2099.02+17.59\simeq2116.62$ s、$t_\mathrm{d}=5738.9928-2116.62=3622.3778$ s です。日照経路の効率は 0.9、$X_\mathrm{e}=0.6$、$X_\mathrm{bat}=0.97$、$D_\mathrm{lim}=0.30$ です。`DOWNLINK` の負荷は日照中も蝕中も 18.72275 W です。

| 量 | 式 | 値 |
|---|---|---|
| $P_\mathrm{req}=\dfrac{18.72275\times2116.62/0.6+18.72275\times3622.3778/0.9}{3622.3778}$ | (15) | 39.036 W |
| $C_\mathrm{req}=18.72275\times2116.62/(0.30\times0.97)$ | (15) | 136 181.6 J |
| $P_\mathrm{ref}=1361\times0.295\times0.88\times0.229414=81.056$ W（0.229414 m² はパネルの $A_ik_i$ の和）、$\rho=81.056/0.29896\times0.231805$（$A_\mathrm{des}=0.29896$ m²、$k_\mathrm{inc}=0.231805$） | (14) | 62.85 W/m² |
| $A_\mathrm{req}=39.036/62.85$ | (15) | 0.6211 m²（プログラムの `smad`: 0.62112 m²、136 181.63 J） |
| 時系列の側、同じモード、最長の蝕の日（2027-06-02。β 角と $\lvert\beta\rvert$ が最小の日でもある） | (13) | 0.1606914 m² と 98 760.03 J |
| もう 1 つの候補、β 角が最大の日（2028-02-10、$\beta=0.4540$ rad、蝕 2061.3 s） | (13) | 0.1431106 m² と 91 776.14 J |
| `time_series` の基準での余裕（搭載 0.29896 m²、162 000 J） | — | 面積が +0.860、容量が +0.640 |

`DOWNLINK` はナディア指向で、デモのパネルは機体に固定されていて面積の大半が軌道面の法線を向くので、β 角が大きいほど発電が増え、蝕も短くなります。そのため最長の蝕の日が面積もエネルギーも最大で、両方を決めます。天頂を向くパネルは毎日 $\propto\cos\beta$ で発電するので、その場合は $\lvert\beta\rvert$ が最大の日がアレイを決めます（テスト `the_day_of_the_largest_beta_sizes_a_zenith_panel`）。

SMAD の値を使うと面積の余裕は −0.519 になります。SMAD の側はアレイから蝕中の負荷までの往復を $X_\mathrm{e}=0.6$（電池モデルは $0.95\times0.97$）と仮定し、蝕中のエネルギーをアレイの要求にも加えるためです。

### 限界

- 候補日はサンプルしたミッションの日（刻みは `conditions.orbit.eclipse_season.step`、既定は 1 日）から選び、太陽は 1 周のあいだ固定です。サンプルの間の日は見ません。パネルの配置にとって最も厳しい日が β 角の両端とは限らない（発電が $\beta$ に単調でないパネル）ので、評価するのは挙げた日だけです。太陽を回る軌道は見積もれません。
- 親の天体が関わる蝕の候補は `orbit.eclipse_season` が見つけた最長のもので、ほかの（短い）蝕では電池を決めず、どの蝕でもアレイは決めません。
- 時系列の側には 1 周以上の期間が必要で、すべてのパネルを同じ比で拡大縮小します。
- SMAD の側は日照中の平均を 1 つだけ使うので、日照中の電力不足（ナディア指向の固定パネルなど）は見えません。
- 関節のあるパネルでは、時系列の側が動いた法線を使い（`power.solar_sunlit`、式 6a）、`checks` に `joint_pose` が載ります。SMAD の側は全パネルの垂直入射の電力を使うので、関節は見えません。

### 検証とソース

`sizing/tests.rs` は SMAD の式を手計算（`smad_by_hand`）で、`sizing/tests/series.rs` は見積もった設計が前向きのエネルギー収支に合格すること（`sized_design_passes_every_judged_operation`）を、`sizing/tests/season.rs` は候補日を検証します。天頂向きのパネルでの β 角が最大の日（手計算 $\bar P=F\eta\cos\beta/\pi$）、親の天体が関わる蝕での電池（本影と蝕全体で挟む）、モードごとの姿勢則です。ソースは [sizing.rs](../../../crates/lib/analysis/src/power/sizing.rs)、[calculate.rs](../../../crates/lib/analysis/src/power/sizing/calculate.rs) です。

## power.thrust_balance 噴射中のエネルギー収支

### 何に答えるか

低推力の軌道上昇のように、多くの周回にわたって噴射するマヌーバの電気負荷を、電池が支えられるかに答えます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 噴射のモード、基本のモード | ブロックの長さ (16) | マヌーバごとの収支 | `dod` |
| デューティ、日照中のみの指定 | エネルギー収支 (11)〜(13) | 近似の注記 | `energy_balance` |
| 電池、発電 | | | `depleted` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 噴射のモード | — | — | `maneuvers/<ID>.toml` の `method = "propagated"` と `constraints.mode` | そのようなマヌーバが 1 つ以上必要 |
| 日照中のみの指定 | — | — | `constraints.sunlit_only` | false |
| デューティ | $u$ | 1 | `constraints.duty` | 1 |
| 基本のモード | — | — | `analysis.power.base_mode`、なければ有効な並びの最初のモード | 日照中のみ、または $u<1$ のとき必要 |
| 電池、発電、負荷 | — | — | `power.energy_balance` と同じ | 同じ規則 |

### 式

解析はマヌーバごとに負荷のパターンを作り、そのパターンでエネルギー収支 (11) から (13) を動かします。マヌーバやスラスタは伝播しません。噴射中の負荷は噴射のモードが与え、スラスタが休む間の負荷は基本のモードが与えます。

- 連続で制限なしの噴射（$u=1$、日照中のみの指定なし）: 噴射のモードを常に動かします。
- 日照中のみの噴射: 日照中は噴射のモードを動かし、蝕中は基本のモードの蝕中の負荷を適用します。$u<1$ でも、日照中は噴射のモードを全デューティで適用します（保守側の扱いで、注記は `duty_as_full_sunlit`）。
- 制限なしの噴射で $u<1$: 1 周を、噴射のブロックとそのあとの基本のモードのブロックの並びにします（注記は `duty_as_block_per_orbit`）。1 つの連続したブロックは、1 周に噴射を散らすより電池を深く放電させます。

最初の 2 つのパターンは発電にケースのモードの姿勢則を使い、ブロックのパターンは各ブロックのモードが姿勢則を持っていればその姿勢則を使います。ブロックのパターンでは、ブロックの長さ（s）は次のとおりです。

```math
t_\mathrm{on}=u\,T,\qquad t_\mathrm{base}=(1-u)\,T
\tag{16}
```

$T$ は周期（周回を繰り返さない軌道では期間）です。$0<u\le1$ を外れたデューティは拒否し、基本のモードが必要なのにないときは入力エラーです。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `thrusts[].maneuver`、`mode`、`base_mode` | — | マヌーバ、噴射のモード、休止中のモード |
| `thrusts[].sunlit_only`、`duty`、`note` | 1 | 使った入力と、適用した近似 |
| `thrusts[].balance` | W、J、1 | エネルギー収支のケース 1 つ分（負荷、余裕、充電状態、検査、時系列） |

### 検査と判定

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `dod`、`energy_balance`、`depleted` | エネルギー収支と同じ | エネルギー収支と同じ | エネルギー収支と同じ |

パターンは解析期間を通した連続の運用として評価します。注記 `duty_as_full_sunlit` と `duty_as_block_per_orbit` はどの近似を適用したかを示します。

### 計算例

標準のデモはマヌーバが数値伝播を使わないので `missing_inputs` を返します。私的なコピーで、`RAISE` を `method = "propagated"`、`constraints.mode = "DOWNLINK"`、`constraints.duty = 0.5` に変え、`sunlit_only = true` は残しました。基本のモードは `NOMINAL`（並びの最初のモード）です。注記は `duty_as_full_sunlit` で、`DOWNLINK` を日照中に全デューティで適用します。負荷は日照中が 18.72275 W、蝕中が 8.58985 W（`NOMINAL` の蝕中の負荷）です。

| 量 | 式 | 値 |
|---|---|---|
| 平均負荷: $0.63879\times18.72275+0.36121\times8.58985$（日照割合 0.63879） | — | 15.0626 W |
| 上位のナディア指向の姿勢則での平均発電 | (10) | 10.8247 W |
| 平均の収支 $10.8247-15.0626$、1 周あたり $-4.2379\times5738.99$（電池の損失を除く） | — | $-4.2379$ W、$-24\,322$ J |
| 電池の効率を含む 1 周あたりのエネルギー余裕（放電を 0.97 で割り、充電に 0.95 を掛ける） | (13) | $-25\,497.77$ J |

電池は空になり、`dod`、`energy_balance`、`depleted` の検査はすべて違反になります。

### 限界

- この電気的な代理計算はマヌーバを伝播せず、個々のパルスも追いません。
- 日照中のみの噴射でデューティが 1 未満のときは、日照中を全デューティで扱うので、負荷を過大に見積もります。制限なしの噴射では連続したブロックは保守側のケースです。
- 負荷のパターンはどの周回でも同じなので、噴射中の軌道の少しずつの変化は見えません。
- 関節のあるパネルは収支の発電に従い（`power.solar_sunlit`、式 6a）、出力の `checks` に `joint_pose` が載ります。

### 検証とソース

`thrust_balance/tests.rs` は日照中のみの噴射が日照中に噴射して蝕中に休むことと、デューティが 1 未満のときに平均負荷がデューティで重みづけした負荷に等しいブロックの並びになること（`duty_runs_a_block_sequence_with_the_average_load`）を検証します。ソースは [thrust_balance.rs](../../../crates/lib/analysis/src/power/thrust_balance.rs)、[thrust.rs](../../../crates/app/projection/src/power/thrust.rs) です。

## 参考文献

- James R. Wertz and Wiley J. Larson, eds., *Space Mission Analysis and Design*, 3rd edition, Microcosm Press and Kluwer Academic Publishers, 1999. 電源サイジングの式 (15) はこの形に従います。
- Oliver Montenbruck and Eberhard Gill, *Satellite Orbits: Models, Methods and Applications*, Springer, 2000. 3.4.2 節は、式 (7) から (9) の円錐影モデルを与えます。
- データモデルの[電源サイジングと設計設定](../../model.md#55-reverse-computed-power-sizing-powersizing)。
