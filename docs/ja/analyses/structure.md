# 構造解析

部品の配置から、質量分布、干渉、打ち上げ荷重、振動、打ち上げ機やディスペンサーの制約への適合を求める解析です。概念設計の初期に、寸法や配置を決める判断を支えます。幾何の結果はすべて部品の箱（各部品の `size`）から計算するので、箱による近似の精度がそのまま結果の精度になります。

| 解析 | 目的 | 主な入力 | 主な出力 |
|---|---|---|---|
| `structure.mass_properties` | 質量と慣性を求めます | 部品の質量、箱、配置 | 質量、重心、慣性テンソル |
| `structure.external_geometry` | 外形を測ります | 向き付きの部品箱 | 投影面積と図心、露出面積 |
| `structure.interference` | 箱の重なりを調べます | 箱、取付の連鎖、許容差 | 重なり深さ、縁の接触、最小すき間 |
| `structure.cone_clearance` | 円錐内の遮りを調べます | 箱、軸、半頂角、距離上限 | 遮りの距離と角度 |
| `structure.static_load` | 取付部の準静的荷重を見積もります | 質量、取付ツリー、荷重倍数 | 力、曲げモーメント、安全余裕 |
| `structure.modal_estimate` | 一次固有振動数を見積もります | 板の形状、材料、取付質量 | 局所の固有振動数、該当する余裕 |
| `structure.modal_fem` | 連成した固有モードを求めます | 板、部材、質量、拘束 | 固有振動数、有効質量比、任意のモード形状 |
| `structure.launch_fit` | 打ち上げ条件と比べます | 打ち上げの選択、外形、質量、モード | 質量、寸法、固有振動数の判定 |

## 共通の前提

配置、慣性、投影、すき間は、右手系の機体座標で表します。部品の局所原点は箱の中心で、箱の辺は部品自身の軸に沿った `size` です。取付の連鎖に沿って平行移動と回転を合成し、機体座標にします。打ち上げ解析では機軸が機体の $Z$ 軸、横方向が $X$ 軸または $Y$ 軸です。これらの解析は静的な幾何か打ち上げ時のモデルなので、軌道のサンプル点も姿勢則も使いません。

どの配置を使うかは解析ごとに違います。

- `structure.static_load`、`structure.modal_estimate`、`structure.modal_fem`、`structure.launch_fit` は打ち上げ解析です。配置は `conditions.launch.configuration` から取り、指定がなければ基本配置です。
- `structure.mass_properties`、`structure.external_geometry`、`structure.interference`、`structure.cone_clearance` は、選んだケースのフェーズの形態を使います。ケースがなければ基本配置です。
- 実行時に形態を明示すると、どちらの規則よりも優先されます。

[設計モデル](../../model.md#56-launch-vehicle-dispenser-and-launch-fit-5)も参照してください。員数（`count`）は、記録した姿勢に重ねて置いた同じ部品の個数です。質量には員数を掛け、幾何ではその個数分を 1 個の箱で表します。

余裕を返す検査はすべて同じ定義 $\mathrm{margin} = \text{capability}/\text{demand} - 1$ を使います（`sat_analysis::spec` の `ratio_margin`）。能力が要求を満たすと余裕は 0 以上です。要求が 0 なら余裕は無限大で、出力では値なしになります。

## structure.mass_properties 質量特性

### 何に答えるか

機体の重心はどこにあり、その重心まわりで慣性がどう分布しているかを求めます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 部品の質量、員数 | 重心 (1) | 総質量 $M$ | `mass` |
| 箱、配置 | 箱の慣性、平行軸 (1) | 重心 $\mathbf r_{\mathrm{cm}}$ | |
| 質量上限 | 主軸 | 慣性 $\mathbf J$、主慣性モーメント | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 単体質量と員数 | $m_i,N_i$ | kg, 1 | `mass`、`count` | 質量が 1 つ以上必須、員数は 1。読めない `mass` は不足入力 |
| 箱の寸法と配置 | $a_i,b_i,c_i,\mathbf r_i,\mathbf R_i$ | m, m, m, m, 1 | `size`、取付の連鎖、形態 | 寸法がなければ質点、配置がなければ原点で回転なし |
| 質量上限 | $M_{\mathrm{lim}}$ | kg | 質量バジェットの要求 `constraint.value` | 任意 |
| 重心の許容箱、固有慣性 | — | m, kg·m² | ライブラリの `com_box`、`inertia` | 設計からの射影では未設定 |

### 式

各部品は剛体で、質量は部品の原点にあるとします。部品自身の慣性は、`size` の均質な中実の箱か、寸法がなければ質点のもの（慣性 0）です。ライブラリの単体あたりの固有慣性テンソルは、箱のテンソルの代わりに使い、員数を掛けます。出力の質量は乾燥状態のタンクを含む部品そのものの質量で、搭載推薬は `propulsion.mass_properties` で扱います。

$M_i$ と $M$ は部品群の質量と総質量（kg）です。$\mathbf r_{\mathrm{cm}}$ と $\mathbf d_i$ は機体の重心と、そこから部品までのオフセット（m）です。$\mathbf I_3$ は単位行列です。$\mathbf J_i$ は部品中心まわりの箱のテンソル（局所軸）、$\mathbf J$ は機体の重心まわりに組み立てたテンソルで、どちらも単位は kg·m² です。各箱のテンソルは機体軸に回し、平行軸の定理（最後の項）で重心まわりへ移します。

```math
\begin{aligned}
M_i &= N_i m_i,\qquad M=\sum_i M_i,\qquad
\mathbf r_{\mathrm{cm}}=\frac{\sum_i M_i\mathbf r_i}{M},\quad \mathbf d_i=\mathbf r_i-\mathbf r_{\mathrm{cm}},\\
\mathbf J_i &= \frac{M_i}{12}\operatorname{diag}(b_i^2+c_i^2,\ c_i^2+a_i^2,\ a_i^2+b_i^2),\\
\mathbf J &= \sum_i\left[\mathbf R_i\mathbf J_i\mathbf R_i^{\mathsf T}
+M_i\big(\lVert\mathbf d_i\rVert^2\mathbf I_3-\mathbf d_i\mathbf d_i^{\mathsf T}\big)\right].
\end{aligned}\tag{1}
```

![箱の中心と機体の重心、平行な軸、オフセットベクトル](../../assets/figures/structure-inertia.svg)

*各部品の中心まわりの慣性を機体軸に回し、機体の重心からのオフセットベクトルの分だけ移します。*

質量と箱の辺は 0 以上で、総質量は正でなければなりません。主慣性モーメントと主軸は、対称な $\mathbf J$ を巡回ヤコビ法で対角化して求めます。モーメントは昇順で返し、主軸は右手系です。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `summary` | kg, m, kg·m², 1 | 総質量、重心、テンソル、主慣性モーメントと主軸 |
| `items` | kg, 1, kg·m² | 部品群の質量、全体に占める割合、機体の重心まわりの寄与 |
| `checks` | kg または 1 | 該当する質量と位置の検査 |

### 検査と判定

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `mass`（任意） | kg 単位の $M_{\mathrm{lim}}-M$。員数を掛けた質量の成長余裕なしの合計で、システム余裕なし | 余裕が負 | — |
| 重心の許容箱（ライブラリ、任意） | ずれが 0 でない軸での（半幅 ÷ ずれの絶対値 − 1）の最小値 | ずれが半幅を超える | — |

設計からの射影が作る検査は `mass` だけです。

### 計算例

`fixtures/demo-6u` の私的な複製に対して `fune -C target-wt/structure-demo analyze structure.mass_properties --json` を実行します。質量を持つ 38 部品が対象です。大半の部品は `SP_MX` と `SP_PX` のように $x=0$ について鏡像の対になっていて、$\sum M_i x_i$ では打ち消し合います。

| 量 | 式 | 値 |
|---|---|---|
| $M$ | (1) | 5.548 kg |
| `mass` の余裕 | — | $12-5.548=6.452$ kg |
| 残る $M_i x_i$（kg·m） | (1) | `RW_X` −0.003040、`RW_Y` −0.003000、`RW_Z` 0.003300、`SAP_PY` 0.009000、`CELL_MOD_1` から `_4` 0.002704 |
| $x_{\mathrm{cm}}$ | (1) | $0.008964/5.548=0.001615717$ m |
| $\mathbf r_{\mathrm{cm}}$ | (1) | $(0.001615717,0.009821918,0.003231435)$ m |
| `BUS_FRAME` の $xx$ 項（0.62 kg、箱 0.1 × 0.226 × 0.366 m） | (1) | $0.009559987+0.000066286=0.009626272$ kg·m² |
| `BUS_FRAME` の質量の割合 | — | $0.62/5.548=0.111752$ |
| `CELL_MOD_1` の $xx$ 項（0.013 kg、箱 0.3018 × 0.05 × 0.0003 m、$Y$ 軸まわりに 90° 回転） | (1) | $0.000101382+0.000232444=0.000333825$ kg·m² |
| 機体全体の $J_{xx}$ | (1) | 0.112280794 kg·m² |

`BUS_FRAME` の重心からのオフセットは $\mathbf d=(-0.001616,-0.009822,-0.003231)$ m です。回した `CELL_MOD_1` は長辺が機体の $Z$ 軸に沿うので、局所の $zz$ モーメントが機体の $xx$ モーメントになります。

### 限界

- 箱の寸法からは質量分布の不均一、内部の空洞、部品の重心の偏りは分かりません。
- 同じ点に重ねて表した員数分は、実際の間隔を省いています。
- 慣性乗積は箱に対しては厳密ですが、結果の精度は各箱の配置の精度までです。

### 検証とソース

`mass_properties.rs` のテストが、手計算の結果と比べています。対象は単一の箱、2 つの質点（平行軸の定理）、0 でない慣性乗積、軸を入れ替える回転した箱、回転した棒の主軸、員数の掛け算と質量検査です。実装は[質量特性](../../../crates/lib/analysis/src/structure/mass_properties.rs)、[射影](../../../crates/app/projection/src/structure.rs)、[対称行列の固有値分解](../../../crates/lib/astro/src/math/eigen.rs)です。

## structure.external_geometry 外形

### 何に答えるか

方向ごとに機体がどれだけの断面積を見せるか、投影の図心はどこか、箱の表面がどれだけ露出しているかを求めます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 向き付きの部品箱 | 輪郭の和集合 (2) | 投影面積 $A$ | — |
| 投影方向 | 図心 (2) | 図心 $\mathbf c$ | |
| | 半球の平均 (2) | 平均 $\overline A$、サンプルの最小と最大 | |
| | 露出面 (2) | 露出面積 $A_{\mathrm{exposed}}$ | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 向き付きの箱 | $B_i$ | m | `size`、取付の配置、形態 | 使える箱が 1 つ以上必須 |
| 投影方向 | $\hat{\mathbf d}$ | 1 | 機体軸と、解析内の標準的な求積方向 | 3 軸と 384 個の求積方向 |

正の `size` を持たない部品は、一覧に載せて計算から外します。箱が 1 つもなければ、射影が不足入力として報告します。

### 式

1 つの箱を $\hat{\mathbf d}$ に沿って見た輪郭は、8 つの角を、機体原点を通り $\hat{\mathbf d}$ に垂直な平面へ投影した点の凸包です。投影面積はこれらの輪郭の和集合の厳密な面積で、箱どうしが隠し合う部分は 2 度数えません。和集合は、すべての頂点の高さと辺の交点の高さで帯に分けて掃引するので、格子も刻み幅の調整値もありません。

![重なる 2 つの輪郭を水平な帯に切り、和集合の区間と図心を示した図](../../assets/figures/structure-silhouette.svg)

*平面を、すべての頂点の高さと辺の交点で帯に切り、和集合を厳密に測ります。*

和集合の図心は、その平面上の機体座標の点です。空力トルクと太陽輻射圧トルクの解析は、これを輪郭に一様な荷重がかかるときの圧力中心として使い、トルクの腕は、同じ平面に投影した重心との差です。

$\mathcal U$ は投影した輪郭、$\mathbf x$ はその平面上の点（m）、$A$ はその面積（m²）、$\mathbf c$ は図心（m）です。$A_f$ は箱の面の面積、$A_{\mathrm{covered},f}$ はその面で、ほかの箱の接地面の和集合が覆う面積で、どちらも m² です。$\theta$ と $\varphi$ は極角と方位角（rad）です。$A(\theta,\varphi)=A(-\hat{\mathbf d})$ は反対向きでも等しいので、全球の平均は半球の積分で求まります。

```math
\begin{aligned}
\mathcal U &= \bigcup_i (\mathbf I_3-\hat{\mathbf d}\hat{\mathbf d}^{\mathsf T}) B_i,\quad
A=\int_{\mathcal U}dA,\quad \mathbf c=\frac{\int_{\mathcal U}\mathbf x\,dA}{A},\\
\overline A&=\frac1{2\pi}\int_0^{2\pi}\int_0^{\pi/2} A(\theta,\varphi)\sin\theta\,d\theta\,d\varphi,\qquad
A_{\mathrm{exposed}}=\sum_f(A_f-A_{\mathrm{covered},f}).
\end{aligned}\tag{2}
```

**方向。** まず 3 本の機体軸を評価し、続いて半球上の積型ガウス・ルジャンドル則を使います。極角は重み $\sin\theta$ つきの 12 点、方位角は 4 つの象限それぞれ 8 点で、合計 $12\times32=384$ 方向です（箱の投影面積の折れ目は象限の境界上にあります）。最小値と最大値は 387 方向すべてから取るので、最大値は真の最大値の下限、最小値は真の最小値の上限です。

**露出面積。** 面ごとに測ります。8 つの角がすべて別の 1 つの箱の 0.1 mm 以内の内側にある箱は内部の箱で、面を露出させず、ほかを覆いもしません。内部でない箱の各面で、平面を横切るほかの箱の断面と、0.1 mm 以内で接する箱の接触面を和集合にして引きます。露出した面は、法線の成分が最大の軸と符号で振り分けます。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `projected` | m², m | X、Y、Z の面積と図心 |
| `mean_projected_area`、`min_projected`、`max_projected` | m², 1 | 方向平均と、サンプル方向での最小値と最大値（方向つき） |
| `exposed_area`、`exposed_by_direction`、`exposed_by_part` | m² | 露出面積の合計 |
| `internal_parts`、`skipped`、`repeated` | — | 内部判定と幾何の診断 |

### 検査と判定

`external_geometry` は `ok` の要約だけで、面積のしきい値も余裕もありません。使えない箱は一覧に出し、使える箱が 1 つもなければ、解析は入力エラーで止まります。

### 計算例

`fune -C target-wt/structure-demo analyze structure.external_geometry --json` を実行します（基本配置で、パドル `SAP_PY` は展開した状態、箱は 36 個）。`EPT` は 0.09 × 0.09 × 0.06 m の箱で、中心が $(0,0.06,-0.155)$ m なので、$z=-0.185$ から $-0.125$ m に広がります。`BUS_FRAME`（$z\ge-0.183$ m）から 2 mm はみ出しているため、内部ではありません。$-z$ 面は `PANEL_MZ`（$z=-0.184$ から $-0.182$ m）の 1 mm 外側にあり、許容差 0.1 mm を超えるので、全面が露出します。4 つの側面では $z<-0.184$ m の部分が、フレームにもパネルにも覆われない幅 1 mm × 0.09 m の帯になります。$+z$ 面は覆われます。

| 量 | 式 | 値 |
|---|---|---|
| X 方向の投影面積 | (2) | 0.1669586 m² |
| X 方向の図心 | (2) | $(0,0.111321925,0.0000123983)$ m |
| 平均 $\overline A$ | (2) | 0.108341992 m² |
| サンプルの最小（$Z$ 方向）、最大 | (2) | 0.02513985 m²、0.17222397 m² |
| 方向数 | — | $3+12(4\times8)=387$ |
| 内部の部品 | — | 15 個。たとえば `BAT` は `BUS_FRAME` の内部 |
| `EPT` の露出面積 | (2) | $0.0081+4(0.00009)=0.00846$ m² |
| 6 つの露出面積 | (2) | $2(0.39107510+0.11034686+0.02513750)=1.05311892$ m²。`exposed_area` と等しい |

### 限界

- サンプルから得た最小値と最大値は、観測した範囲の境界にすぎません。
- 複数の箱で合わせて囲まれていても、単一の箱には囲まれていない箱は、露出した面を持つことがあります。
- 図心は投影面への一様な荷重を仮定し、面ごとに異なる係数は扱いません。
- 384 方向の平均は、1 つの箱の閉じた式と、軸に平行な箱で約 $10^{-15}$、任意の角度に回した箱で約 $10^{-3}$ の範囲で一致します（コードコメントにあるランダムな 40 通りの向きでのテスト）。

### 検証とソース

`external_geometry/tests/report.rs` は、0.3 × 0.2 × 0.1 m の単一の箱を調べます。投影面積は 0.02、0.03、0.06 m²、平均は $(xy+yz+zx)/2=0.055$ m²、表面積は 0.22 m² です。ほかのテストは、半球の平均と閉じた式の比較、剛体運動への不変性、露出面積と手で数えた表面積の比較を行います。実装は[報告](../../../crates/lib/analysis/src/structure/external_geometry.rs)、[幾何](../../../crates/lib/analysis/src/structure/external_geometry/geometry.rs)、[露出面積](../../../crates/lib/analysis/src/structure/external_geometry/exposed.rs)です。

## structure.interference 部品の干渉

### 何に答えるか

関係のない部品の箱のうち、許容差を超えて重なるものはどれか。また、浅くて細長い重なりのうち、縁の接触に見えるものはどれかを調べます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 箱、取付の連鎖 | 射影半径、すき間 (3) | 貫入 $d_{\mathrm{pen}}$ | `overlap:<first>:<second>` |
| 許容差 $\delta$ | 貫入深さ (3) | 重なり、縁の接触 | `interference` |
| 承知済みの所見 | 縁の接触の判定 | 最小すき間 | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 向き付きの箱と取付関係 | $\mathbf r_A,\hat{\mathbf u}_{Ai},h_{Ai}$ | m, 1, m | `size`、配置、取付の連鎖 | 使える箱のない部品は対象外 |
| 貫入の許容差 | $\delta$ | m | `analysis.structure.interference_tolerance` | 0.0001 m |
| 承知済みの所見 | — | — | `analysis.structure.acknowledged`、`finding = "interference"` | なし |

### 式

凸な 2 つの箱はある軸の上で射影が離れていれば、互いに離れています。箱の場合は両方の箱の面法線と、辺の方向どうしの外積だけを調べれば十分です（分離軸定理、最大 15 軸）。これらの軸での最大のすき間が符号つきの分離量です。負の値は貫入深さで、その軸に沿って一方の箱をその量だけ動かせば分離します。離れている箱では最大のすき間は真の距離の下限で、2 つの面が向き合うときは一致します。

![候補の軸に 2 つの箱を投影し、半長 s_A と s_B、すき間 g を示した図](../../assets/figures/structure-sat.svg)

*各候補軸でのすき間は、中心間の距離から 2 つの射影半径を引いた値です。*

候補となる各単位軸 $\hat{\mathbf n}$ について、箱 $A$ は中心 $\mathbf r_A$、単位局所軸 $\hat{\mathbf u}_{Ai}$、半長 $h_{Ai}$ を持ちます。$s_A$ は射影半径、$g$ は符号つきの軸方向のすき間、$d_{\mathrm{pen}}$ は貫入で、単位はすべて m です。箱 $B$ にも同じ記法を使います。

```math
s_A(\hat{\mathbf n})=\sum_i h_{Ai}|\hat{\mathbf n}\cdot\hat{\mathbf u}_{Ai}|,\qquad
g(\hat{\mathbf n})=|\hat{\mathbf n}\cdot(\mathbf r_B-\mathbf r_A)|-s_A-s_B,\qquad
d_{\mathrm{pen}}=\max(0,-\max_{\hat{\mathbf n}}g).
\tag{3}
```

順序のない組を ID 順に走査します。同じ取付の連鎖にある組（一方が他方の祖先）は判定しませんが、兄弟や別の枝にある部品は常に判定します。$d_{\mathrm{pen}}\le\delta$ なら、その組は重なりではなく、すき間 $\max(0,g)$ が最小すき間の候補になります（接している組は 0）。

**縁の接触。** パネルの箱は取付先の面に中心を置くので、共有する角で板厚の半分ずつ重なります。両方の箱の縁に沿った細長い切れ端は、貫入が許容差を超えていても、縁の接触として報告します。相手の箱の射影のうち箱の範囲と重なる区間の、軸 $k$ に沿った長さを $e_k$、$t$ を 2 つの箱の最短辺のうち小さいほう、$\epsilon=\max(\delta,10^{-9}\,\mathrm{m})$ とします。両方の箱で、区間が最も長い軸を縁の方向、残る 2 軸を断面とします。断面の 2 つの区間はどちらも $e_k\le t+\epsilon$ を満たし、箱の端から $\epsilon$ 以内で終わらなければなりません。縁の方向の長さは断面の長いほうの区間の 4 倍以上、体積の上限 $\prod_k e_k$ のうち小さいほうは、小さいほうの箱の体積の 2 % 以下が必要です。ほかの重なりは貫入が深い順に報告し、承知済みの組（どちらの順序でも）と照合します。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `parts_judged`、`pairs_judged`、`pairs_in_mount_chain` | 1 | 使える部品、比較した組、取付の連鎖で除いた組の数 |
| `overlaps` | m, 1 | 貫入、分離方向、承知の有無 |
| `edge_contacts`、`min_clearance` | m | 細長い切れ端と、許容差を超えて重ならない組の最小すき間 |
| `skipped`、`repeated`、`checks` | — | 対象の範囲と判定 |

### 検査と判定

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `overlap:<first>:<second>` | — | なし | 承知されていない重なりごと |
| `interference` | — | なし | 重なりがなければ `ok` の要約（箱が 2 つ未満でも） |

承知済みの重なりは、理由で始まる文を付けた `ok` の検査つきで出力に残ります。縁の接触と、許容差以内の接触には検査がありません。

### 計算例

`fune -C target-wt/structure-demo analyze structure.interference --json` を実行します（基本配置で、箱は 36 個、取付の連鎖で除いた組は 57）。`EPT` は $z=-0.185$ から $-0.125$ m、`PANEL_MZ` は $-0.184$ から $-0.182$ m に広がります。$\hat{\mathbf n}=\hat{\mathbf z}$ では、中心間の距離が $|-0.183-(-0.155)|=0.028$ m、射影半径が $0.030$ m と $0.001$ m です。$x$ 軸と $y$ 軸のすき間は約 $-0.095$ m と $-0.098$ m なので、$z$ 軸が最大です。`PANEL_MX` と `PANEL_MY` は、共有する縁に沿って 0.75 × 0.75 × 366 mm 重なり、断面の区間はどちらも $t=1.5$ mm 未満で箱の端に接します。

| 量 | 式 | 値 |
|---|---|---|
| 判定した組 | — | $36(36-1)/2-57=573$ |
| 重なり、縁の接触 | — | 6 件、12 件 |
| `EPT` と `PANEL_MZ` のすき間 $g$ | (3) | $0.028-0.031=-0.003$ m |
| `EPT` と `PANEL_MZ` の $d_{\mathrm{pen}}$ | (3) | 3.00 mm、警告 |
| `SP_MX` と `SS_MX` のような 4 つの太陽センサの組 | (3) | 5.30 mm、警告 |
| `SAP_PY` と `SP_PY` | (3) | 1.00 mm、承知済みで `ok` の検査 |
| `PANEL_MX` と `PANEL_MY` | (3) | 0.75 mm、縁の接触（長さは断面の 488 倍、体積は小さいほうの箱の 0.17 %）、検査なし |
| 最小すき間 | — | 0 m（最初の組は `PANEL_MZ` と `SAP_PY`） |

### 限界

- 外接する箱は干渉を過大に見積もることがあります。
- 最小すき間は分離軸方向の射影すき間で、最短のユークリッド距離とは異なることがあります。
- 縁の接触の判定は経験則で実際の嵌合形状は見ず、走査は 1 つの配置だけで掃引の経路は扱いません。
- 子が祖先の箱からはみ出しても、祖先との組は判定しないので見えません。

### 検証とソース

`interference/tests.rs` は、立方体の貫入と軸、許容差の境界、最小すき間、除外した祖先、承知、パネルの角の切れ端とパネルにめり込んだセンサ、入力順序への非依存を調べます。実装は[干渉の解析](../../../crates/lib/analysis/src/structure/interference.rs)、[箱の分離](../../../crates/lib/analysis/src/structure/interference/obb.rs)、[縁の接触の分類](../../../crates/lib/analysis/src/structure/interference/edge_contact.rs)です。

## structure.cone_clearance 噴流と視野の遮り

### 何に答えるか

機体の部品の箱がスラスタの噴流、センサの視野、アンテナのビームのいずれかに入っていないかを調べます。対象のセンサの役割は `star_tracker`、`sun_sensor`、`camera` です。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 担い手の軸、半頂角 | 頂点 (4) | 頂点 $\mathbf p_0$ | `obstruction:<carrier>:<part>` |
| 担い手と遮る側の箱 | 円錐内の判定 (4) | 遮りの距離、角度 | `cone_clearance` |
| 距離上限 $R_{\mathrm c}$ | 円錐内の最近点 | | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 担い手の軸と半頂角 | $\hat{\mathbf a},\theta$ | 1, rad | スラスタは `direction` の反転と `plume_half_angle`。センサは `boresight` と `fov_half_angle`。アンテナは `boresight` と、半値全幅 `beamwidth` の半分 | 判定する担い手には必須 |
| 担い手と遮る側の箱 | $B_i$ | m | `size`、取付の配置、形態 | 寸法のない遮る側は対象外。寸法のない担い手は部品原点を使う |
| 距離上限 | $R_{\mathrm c}$ | m | `analysis.structure.cone_clearance_range` | 使える箱と担い手の原点を含む、機体軸に平行な箱の対角線 |
| 承知済みの所見 | — | — | `analysis.structure.acknowledged`、`finding = "cone_clearance"` | なし |

軸がない、軸が 0、半頂角がない、半頂角が開区間 $(0,\pi/2)$ の外にある担い手は、`skipped_carriers` に載せて判定しません。

### 式

円錐は頂点 $\mathbf p_0$ を持つ円錐で、頂点を中心とする半径 $R_{\mathrm c}$ の球で切り取ります。頂点は担い手の中心から、軸方向の箱の支持距離だけ離れた点です。軸が箱の軸に沿うときは、中心を通る線が箱から出る点です。軸が斜めのときは支持平面（箱の最も遠い角を通り軸に垂直な平面）までの距離で、その点より先になることがあります。噴射口や受光面は、軸が通る箱の面にあるとみなします。担い手自身の箱と、その取付の連鎖にある部品は判定しません。

![担い手の箱、支持平面、頂点、半頂角と距離上限の球面、円錐を横切る遮る側の箱](../../assets/figures/structure-cone.svg)

*頂点は担い手の箱の支持平面上にあります。有限の円錐を、機体座標で候補となる遮る側の箱ごとに判定します。*

$\mathbf p_0$ は頂点（m）、$\mathbf r_0$ は担い手の中心、$\mathbf q=\mathbf x-\mathbf p_0$ は遮る側の箱の点 $\mathbf x$ へのベクトル（m）です。担い手の箱の軸と半長を $\hat{\mathbf u}_i,h_i$ とします。2 つ目と 3 つ目の条件を満たす点が、有限の円錐の中にあります。

```math
\mathbf p_0=\mathbf r_0+\hat{\mathbf a}\sum_i h_i|\hat{\mathbf a}\cdot\hat{\mathbf u}_i|,\qquad
\mathbf q\cdot\hat{\mathbf a}\ge\lVert\mathbf q\rVert\cos\theta,\qquad
\lVert\mathbf q\rVert\le R_{\mathrm c}.
\tag{4}
```

**探索。** 頂点を原点とした座標で、頂点が箱の内側にあれば、距離も角度も 0 です。そうでなければ、軸とのなす最小の角度は、前方の軸が箱に当たるとき（スラブ法）は 0、当たらなければ箱の 12 本の辺のどれかの上にあります。この角度が半頂角以内なら、箱のうち円錐の内側にある最も近い点（頂点、辺、面からの候補）が遮りの距離です。距離が $R_{\mathrm c}$ を超える箱は報告しません。報告する最小の角度は、距離上限で箱が切られる場合でも、箱全体で求めた値です。遮りは距離順、同じ距離なら部品 ID 順に並べます。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `range`、`cones` | m, rad, 1 | 距離上限と、各円錐の頂点、角度、軸 |
| `cones[].obstructions` | m, rad | 円錐内で最も近い距離、最小の角度、承知の有無 |
| `skipped_carriers`、`skipped`、`checks` | — | 欠けたデータと所見 |

### 検査と判定

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `obstruction:<carrier>:<part>` | — | なし | 承知されていない命中ごと（許容差以内の接線も含む） |
| `cone_clearance` | — | なし | 命中がなければ `ok` の要約 |

承知は順序つきの組（担い手、部品）に一致し、同じ命中を `ok` で記録します。形態を指定した承知は、その形態が有効なときだけ適用されます。符号つきのすき間の余裕はありません。

### 計算例

`fune -C target-wt/structure-demo analyze structure.cone_clearance --json` を実行します（基本配置）。スタートラッカ `STT`（半頂角 10°）は、軸が $-Y$ 方向で、箱の中心が $y=-0.068$ m にあります。箱の 0.09 m の辺が軸に沿うので、支持距離は $0.045$ m です。`SP_MY` の箱の中心は $y=-0.115$ m で、$y$ 方向の厚みは 0.0016 m です。太陽センサ `SS_PY`（半頂角 60°）は、`SAP_PY` と 4 つの `CELL_MOD` の箱に遮られます。

| 量 | 式 | 値 |
|---|---|---|
| 判定した円錐、遮られた円錐 | — | 7 つ、2 つ |
| 距離上限 $R_{\mathrm c}$ | — | 0.599293125 m |
| `STT` の頂点 | (4) | $y=-0.068-0.045=-0.113$ m |
| 頂点に最も近い `SP_MY` の面 | — | $y=-0.115+0.0016/2=-0.1142$ m |
| 遮りの距離、角度 | (4) | $0.1142-0.113=0.0012$ m、0 |

### 限界

- 円錐は視野、ビーム、噴流の近似で、箱は実際の遮りを過大に見せることがあります。
- 軸が斜めだと、支持距離でずらした頂点が、既定の距離上限の範囲の外に出ることがあります。
- 取付の連鎖を除くので、担い手自身の取付先による遮りは見えません。
- サイドローブ、反射、選んだ円錐を超える噴流の広がり、形態による変化は扱いません。

### 検証とソース

`cone_clearance/cone/tests.rs` は、軸上の距離、円錐の内外ぎりぎりでの辺の接線、面の内部での最小（$(3,2.5,0)$ の立方体で距離 4）、頂点の後ろの箱、距離上限での打ち切り、薄板、回した箱を調べます。実装は[円錐の解析](../../../crates/lib/analysis/src/structure/cone_clearance.rs)、[円錐の幾何](../../../crates/lib/analysis/src/structure/cone_clearance/cone.rs)、[射影](../../../crates/app/projection/src/structure/cone_clearance.rs)です。

## structure.static_load 準静的荷重

### 何に答えるか

指定した打ち上げ時の加速度で、各取付部がどれだけの力を受け持ち、入力した許容値に対してどれだけ余裕が残るかを求めます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 部品の質量、取付ツリー | 受け持つ質量 $M_m$ | 力 $F_a,F_l,F_r$ | `interface:<mount>` |
| 荷重倍数 $n_a,n_l$ | 力、モーメント (5) | モーメント $B_m$ | |
| 許容値、安全率 | 安全余裕 (5) | 余裕 $\mathrm{MS}$ | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 部品の質量と取付先 | $M_i$ | kg | `mass`、`count`、取付の親 | 質量がなければ部品を除く。根の取付先は `LV` |
| 軸方向と横方向の荷重倍数 | $n_a,n_l$ | 1 | `conditions.launch.load_axial`、`conditions.launch.load_lateral`、またはカタログの `launch_load_axial`、`launch_load_lateral` | 必須 |
| 降伏の安全率 | $s$ | 1 | `conditions.launch.safety_factor_yield` | 1.25 |
| 横方向の許容値 | $L_l$ | N | `analysis.structure.fastener_allowable` | 任意 |
| 高さ、軸方向と曲げモーメントの許容値 | $h_i,L_a,L_m$ | m, N, N·m | ライブラリの `cg_height`、`allowable_axial`、`allowable_moment` | 射影は与えない。高さは 0 |

### 式

打ち上げ時の加速度が質量に静的に作用するとし、各取付部は取付ツリーでその先にあるすべての質量を受け持ちます。設計経路では `fastener_allowable` の単一の値を、取付部の横方向の力全体と比べ、降伏の安全率だけを有効な係数として読みます。設計の `safety_factor_ultimate` と、材料の `yield_strength`、`ultimate_strength` は、この解析に入りません。ライブラリで複数のケースを与えたときは、軸方向と横方向の荷重はケースごとの最大値を別々に取り、合力は同じケースのベクトルの大きさの最大値を使います。

![PANEL_PY のパドルとパネルの取付ツリーと、各取付部が受け持つ質量](../../assets/figures/structure-static-load-tree.svg)

*取付部が受け持つ質量は、その先に取り付けたすべての質量の和です。値はデモのものです。*

$g_0$ は 9.80665 m/s² です。$M_m$ は取付部 $m$ の下の部分木の質量（kg）で、その取付部に直接取り付けた部品の受け持つ質量の和です。$F_a,F_l$ は取付部の軸方向と横方向の力、$F_r$ は部品 $i$ の合力で、単位は N です。$B_m$ は、$m$ に直接取り付けた部品 $i$ による横方向の曲げモーメント（N·m）で、受け持つ質量が $M_{i,\mathrm{sub}}$、与えた高さが $h_i$ です。$n_{a,k},n_{l,k}$ はケース $k$ の荷重倍数です。$L$ は許容値、$D$ は係数を掛けない要求で、単位は同じです。$\mathrm{MS}$ は無次元の安全余裕で、与えられていて荷重が 0 でない許容値ごとに求め、最小値を取ります。

```math
\begin{aligned}
F_a&=M_m g_0\max_k|n_{a,k}|,\qquad F_l=M_m g_0\max_k|n_{l,k}|,\\
F_r&=M_i g_0\max_k\sqrt{n_{a,k}^2+n_{l,k}^2},\qquad
B_m=g_0\max_k|n_{l,k}|\sum_i M_{i,\mathrm{sub}}h_i,\\
\mathrm{MS}&=\frac{L}{sD}-1.
\end{aligned}\tag{5}
```

加速度はまず条件から求め、なければ該当するディスペンサーか打ち上げ機の値を使い、$g_0$ の倍数に換算します。員数を掛けた質量を取付の連鎖に沿って上へ積算し、循環は拒否します。設計からの射影は打ち上げのケースを 1 つ与え、高さは与えません。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `items` | N | 部品ごとの軸方向、横方向、合力 |
| `mounts` | kg, N, N·m, 1 | 受け持つ質量、荷重成分、モーメント、余裕 |
| `safety_factor`、`checks` | 1 | 適用した安全率と取付部の判定 |

### 検査と判定

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `interface:<mount>` | 最小の $\mathrm{MS}$ | 余裕が負 | —（幅は 0） |

有限の余裕がないときは `ok` です。設定された許容値に対応する荷重がすべて 0 なら "Zero load for all supplied allowable values"、許容値の設定がなければ "No allowable values" と表示します。取付部の項目がない取付部には検査がありません。設計経路では `fastener_allowable` を設定すると全取付部に項目があり、設定しなければどの取付部にもありません。

### 計算例

`fune -C target-wt/structure-demo analyze structure.static_load --json` を実行します。デモは $g_0$ の 6 倍と 2 倍を適用し、安全率は 1.25（書かれた終局の係数 1.4 は影響しません）、許容値は 1500 N です。`PANEL_PY` の取付部は、`SAP_PY`（0.18 kg とセル 0.052 kg）、`SP_PY`（0.1 kg）、`SS_PY`（0.035 kg）を受け持ちます。

| 量 | 式 | 値 |
|---|---|---|
| `LV` の受け持つ質量 | — | 5.548 kg |
| `LV` の $F_l$ | (5) | $5.548\times9.80665\times2=108.8145884$ N |
| `LV` の $\mathrm{MS}$ | (5) | $1500/(1.25\times108.8145884)-1=10.0279331$ |
| `LV` の $F_a$ | (5) | 326.4437652 N（軸方向の許容値はなし） |
| `PANEL_PY` の受け持つ質量 | — | $0.367$ kg |
| `PANEL_PY` の $F_l$ | (5) | $0.367\times9.80665\times2=7.1980811$ N |
| `PANEL_PY` の $\mathrm{MS}$ | (5) | $1500/(1.25\times7.1980811)-1=165.711$ |

### 限界

- 継手の応力、締結具の間の荷重分担、材料の降伏や終局の限界、振動や座屈は扱いません。
- デモの許容値はねじ 1 本のせん断荷重で、取付部の横方向の力全体と比べています。
- 設計からの射影はモーメントの腕も搭載推薬も与えません。

### 検証とソース

`static_load/tests.rs` は、手計算した取付ツリーとモーメントを調べます。0.6 kg を 0.4 kg のパネルに付け、そのパネルをフレームに付けて、機軸 7 g、横 3 g にしたときの 41.19 N、68.65 N、29.42 N、1.471 N·m です。荷重が 0 のときに余裕が値なしになることと、そのときの軸方向の余裕 $50/(1.25\cdot1\cdot9.80665\cdot2)-1=1.0394$、取付の循環の拒否も調べます。実装は[準静的荷重](../../../crates/lib/analysis/src/structure/static_load.rs)、[射影](../../../crates/app/projection/src/structure.rs)、[打ち上げ条件の値](../../../crates/app/projection/src/launch.rs)です。

## structure.modal_estimate 固有振動数の見積もり

### 何に答えるか

理想化した板と片持ち梁のモデルから、一次の固有振動数はいくつになるか。該当する見積もりは既知の最低固有振動数を満たすかを調べます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 板の辺、厚さ | 曲げ剛性、面密度 (6) | 板の $f_{11}$ | 振動数の下限（梁） |
| 材料、取付質量 | 板の振動数 (6) | 梁の $f_l,f_a$ | |
| 梁のデータ、下限 | 梁の根 | 余裕 $f/f_{\mathrm{req}}-1$ | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 板の辺と厚さ | $a,b,t$ | m | パネルの `size`（長いほうの 2 辺）、`thickness` | 必須 |
| 弾性と質量の特性 | $E,\nu,\rho$ | Pa, 1, kg/m³ | `material`、その材料表の `analysis.structure.material.<name>.youngs_modulus`、`poisson_ratio`、`density` | 必須 |
| 板に加える質量 | $m_{\mathrm{ns}}$ | kg | 直接の子の `mass` と `count` | 0 |
| 片持ち梁の形状、剛性、質量 | $L,EI,EA,m,M_t$ | m, N·m², N, kg, kg | ライブラリの `beams` | 設計からはなし。先端質量は 0 kg |
| 最低固有振動数 | $f_{\mathrm{req}}$ | Hz | `min_frequency_lateral`、`min_frequency_axial`（打ち上げ機かディスペンサー）、検証の要求 | 下限がなければ検査なし。梁だけ |

### 式

板は、4 辺を単純支持した一様な等方性の薄板（キルヒホッフ理論）です。直接取り付けた部品の質量は面積に一様に塗り広げます。一次モードは各方向に半波長 1 つの最低次の面外モードで、$m=n=1$ とした Leissa の式です。板の寸法、弾性率、密度は正で、$0\le\nu<0.5$ でなければなりません。$D$ は板の曲げ剛性（N·m）、$\mu$ は面密度（kg/m²）、$f_{11}$ は板の一次振動数（Hz）です。

```math
D=\frac{Et^3}{12(1-\nu^2)},\qquad
\mu=\rho t+\frac{m_{\mathrm{ns}}}{ab},\qquad
f_{11}=\frac{\pi}{2}\left(\frac1{a^2}+\frac1{b^2}\right)\sqrt{\frac{D}{\mu}}.\tag{6}
```

ライブラリは先端に点質量を持てる一様なオイラー・ベルヌーイの片持ち梁（せん断変形と回転慣性なし）も扱い、機体全体を固定端の棒として表します。梁の質量 $m$ が 0 でないとき、振動数方程式の最小の正の根 $x$ から、横方向の振動数 $f_l$（Hz）が決まります。$EA$ と $M_t$ がともにあり $M_t>0$ のときは、軸方向の根 $y$ から $f_a$（Hz）が決まります。根は、曲げは $[10^{-9},1.9]$、軸方向は $[10^{-9},\pi/2]$ の二分法で求めます。

```math
\begin{aligned}
0&=1+\cos x\cosh x+(M_t/m)x(\cos x\sinh x-\sin x\cosh x),&
f_l&=\frac{x^2}{2\pi}\sqrt{\frac{EI}{mL^3}},\\
0&=y\sin y-(m/M_t)\cos y,&
f_a&=\frac{y}{2\pi}\sqrt{\frac{EA}{mL}}.
\end{aligned}
```

梁の質量が 0 のとき、先端質量だけの横方向と軸方向の振動数は、$\sqrt{3EI/(L^3M_t)}/(2\pi)$ と $\sqrt{EA/(LM_t)}/(2\pi)$ です。梁の質量が 0 でなく先端質量が 0 のときは、横方向の根は $x=1.8751$、軸方向の振動数は $\sqrt{EA/(mL)}/4$ です。軸方向の振動数には $EA$ が必要です。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `results` | Hz, 1 | 要素と種類ごとの振動数、任意の要求値と余裕 |
| `checks` | 1 | 下限がある場合の比較 |

### 検査と判定

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| 振動数の下限 | $f/f_{\mathrm{req}}-1$（$f$ は見積もり、Hz） | 余裕が負 | —（幅は 0） |

設計経路は要求の検査なしで、局所の板の行を返します。

### 計算例

`fune -C target-wt/structure-demo analyze structure.modal_estimate --json` を実行します。`PANEL_MX` は、$a=0.366$ m、$b=0.226$ m、$t=0.0015$ m、$E=68.9\times10^9$ Pa、$\nu=0.33$、$\rho=2700$ kg/m³ です。取り付けた質量は $0.21+0.035=0.245$ kg です。

| 量 | 式 | 値 |
|---|---|---|
| $D$ | (6) | $68.9\times10^9(0.0015)^3/(12\times0.8911)=21.7463$ N·m |
| $\mu$ | (6) | $2700\times0.0015+0.245/0.082716=7.0118$ kg/m² |
| $f_{11}$ | (6) | $\frac{\pi}{2}(7.4653+19.5787)\sqrt{21.7463/7.0118}=74.81$ Hz |
| $f_{11}$（丸めない値） | (6) | 74.8102603 Hz。板の行と一致 |

### 限界

- 一次の板のモードは、質量を塗り広げた単純支持の板 1 枚を表します。機体の継手、支持レール、集中した部品の配置には、連成した有限要素モデルが必要になることがあります。
- 梁のモデルにはせん断変形がありません。

### 検証とソース

`modal_estimate.rs` は、単純支持の正方形板を手計算で調べます（$D=52.37$ N·m、$\mu=5.4$ kg/m²、244.6 Hz。取り付けた質量が板の質量に等しいと $1/\sqrt2$ 倍になること）。ほかに、一様な片持ち梁の根 $x=1.875104$、先端質量の極限とレイリーの式 $M+33m/140$ との比較、判定を調べます。実装は[閉じた式による見積もり](../../../crates/lib/analysis/src/structure/modal_estimate.rs)、[板の入力](../../../crates/app/projection/src/structure/panel.rs)、[二分法](../../../crates/lib/astro/src/math/roots.rs)です。

## structure.modal_fem 有限要素法による固有値解析

### 何に答えるか

選んだ打ち上げ時の支持のもとで、構造の連成した最低次のモードは何か。そのうち、機体全体の参加が大きいものはどれかを求めます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| パネル、フレームの部材 | シェルと梁の剛性 | 振動数 $f$ | — |
| 質量、メッシュ、継手 | 集中質量行列 | モードの種類 | |
| 打ち上げ時の支持 | 固有値問題 (7) | 有効質量比 $\eta_d$ | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 板の形状、弾性、質量 | $a,b,t,E,\nu,\rho,m$ | m, m, m, Pa, 1, kg/m³, kg | パネルの `size`、`thickness`、`material`（modal_estimate と同じ）、`mass`、`count`、取付ツリー、`analysis.structure.modal.tie.<part>` | 必須。質量は密度 × 厚さ × 面積。tie は任意 |
| フレームの形状と断面 | — | m | 構体部品の `size`、`member_width`、`member_wall`、`material`、`mass` | 幅がなければ部材の剛性なし。肉厚がなければ中実 |
| 要素の大きさ、併合の許容差 | $h,\delta$ | m | `analysis.structure.modal.mesh_size`、`analysis.structure.modal.joint_tolerance` | 0.025 m と最短の板の辺の 1/4 のうち小さいほう。0.001 m |
| 打ち上げ時の支持 | — | — | `conditions.launch.launch_constraint`、`conditions.launch.launch_constraint_face`、またはカタログの属性 | 必須。必要なら面も指定 |
| 求めるモード数 | $n$ | 1 | ライブラリの `mode_count` | 単独は 6、打ち上げ適合は 12 |

ライブラリだけの入力は、`distributed_mass`、`drilling_factor`（既定値 0.1）、斜めのパネル、外形つきの集中質量です。

### 式

パネルの中央面を 4 節点の平らなシェル要素（節点あたり 6 自由度、双一次の形状関数、2 × 2 のガウス積分）に、フレームの部材を、せん断変形のない 2 節点のオイラー・ベルヌーイ梁要素に分けます。モデルは線形で、傾向を見るためのものです。

**シェル要素。** 剛性は、膜（平面応力）、曲げ（ライスナー・ミンドリン）、横せん断（MITC4。$k_s=5/6$ で、せん断ロッキングを防ぎます）、ドリリングの罰金項（$\gamma_d=0.1$）の和です。フレームの断面は中実か角パイプです。

![局所軸、節点あたり 6 自由度、ガウス点、MITC4 の評価点を示した 4 節点のシェル要素](../../assets/figures/structure-fem-element.svg)

*すべてのパネルに使う要素です。*

**質量とメッシュ。** 質量行列は集中質量です。各シェル要素は質量の 4 分の 1 を各節点に与え、回転慣性 $(m_e/4)t^2/12$ を付け、梁と部品の質量は並進だけです。パネル（役割 `panel`）は軸ごとの共通の格子（セルは $h$ 以下）に載り、縁と T 字で節点を共有するので、剛に結合します。斜めのパネルは節点が一致する所だけで結合します。役割が `structure` で `member_width` がある部品は、箱の辺に沿う梁の部材になります。部品の質量は、`analysis.structure.modal.tie` で指定したパネルに、次に取付の連鎖で最初に見つかるパネルかフレームに、どちらもなければ最も近いパネルに取り付け、含まれる要素の節点に剛性なしで足します。

![シェルパネルの格子、フレームの部材、軸方向と横方向を拘束した支持レール](../../assets/figures/structure-fem.svg)

*共有する節点でパネルのシェルを結合します。レール支持は、軸方向の 4 本の辺の節点で横方向の並進を、その角で軸方向の並進を固定します。*

**境界条件。** 支持の種類と面は `conditions.launch.launch_constraint`、なければディスペンサー、なければ打ち上げ機から取ります。機軸は機体の $Z$ 軸です。各種類は、すべての節点を囲む箱の面や辺の上にある節点の自由度を、併合の許容差以内で固定します。

| 種類 | 固定する自由度 |
|---|---|
| `base_fixed` | 選んだ面の 6 自由度すべて |
| `rails` | $Z$ に平行な 4 本の辺の横方向 2 並進と、8 つの角の $Z$ |
| `tabs` | 選んだ面のうち $Z$ に平行な 2 本の辺の 3 並進 |
| `fixed` | 選んだ面の 3 並進 |
| `free` | なし。剛体モードが 6 つ現れる |

`rails` と `free` 以外は面が必要で、`tabs` では $Z$ に平行な面が必要です。

機体軸で組み立てた全体の剛性 $\mathbf K$ と対角の質量 $\mathbf M$ から、自由な自由度だけで一般化固有値問題を解きます。$\boldsymbol\phi$ は質量で正規化したモード、$\lambda$ はその固有値（s⁻²）、$f$ は振動数（Hz）です。軸 $d$ について、$\mathbf r_d$ はその軸上の自由な並進の自由度を選ぶベクトル、$M_{\mathrm{tot}}$ は固定した自由度の質量を含むモデル全体の質量（kg）です。1 つの軸の有効質量比は全モードで足すと 1 以下になります。

```math
\mathbf K\boldsymbol\phi=\lambda\mathbf M\boldsymbol\phi,\quad
\boldsymbol\phi^{\mathsf T}\mathbf M\boldsymbol\phi=1,\quad
f=\frac{\sqrt{\max(0,\lambda)}}{2\pi},\qquad
\eta_d=\frac{(\mathbf r_d^{\mathsf T}\mathbf M\boldsymbol\phi)^2}{M_{\mathrm{tot}}}.\tag{7}
```

最低 $n$ 個のモードは、レイリー・リッツ射影つきのシフト付き逆部分空間反復で解きます（[ソルバー](../../../crates/lib/astro/src/math/subspace.rs)）。返した最大の固有値より下の固有値の取りこぼしがないかをスツルム数で確かめ、あればエラーを返します。最後に返した固有値と同じ固有値が続くときは、`cluster_split` を立てます。0.01 Hz 未満のモードは `rigid` です。ほかのモードのうち、$\eta_d$ の最大値が 0.05 未満のものは `local`、残りは $Z$ の比が横方向の大きいほうの比以上なら `axial`、そうでなければ `lateral` です。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `modes`、`lowest_axial`、`lowest_lateral` | Hz, 1 | 振動数、分類、支配的な軸、有効質量比 |
| そのほかの出力 | — | `model`、`iterations`、`cluster_split`、`joints`、`attachments`、`frames`、`total_mass`、任意の `detail`。`fune analyze structure.modal_fem --json` を参照 |

### 検査と判定

単独の解析は打ち上げ機の振動数の検査なしでモードを報告します。振動数の適合は[打ち上げ適合](#structurelaunch_fit-打ち上げ適合)で判定します。

### 計算例

`fune -C target-wt/structure-demo analyze structure.modal_fem --json` を実行します。デモは `STOWED` と `rails` を使い、要素の大きさは 0.025 m です。`BUS_FRAME` は幅 8 mm、肉厚 1.5 mm の中空です。

| 量 | 式 | 値 |
|---|---|---|
| 自由度 | — | 502 節点で $502\times6=3012$、136 が固定、残りは $3012-136=2876$ |
| 要素 | — | シェル要素 500 個、`BUS_FRAME` の 12 本の辺に梁部材 116 個 |
| モデルの質量、反復 | — | 5.548 kg、8 回、6 つのモード |
| モード 1 | (7) | 145.0441 Hz、局所（有効質量比の最大値 0.00426875 で 0.05 未満） |
| モード 2 | (7) | 158.2735 Hz、最初の横モード、$\eta_X=0.0757410$ |
| モード 4 | (7) | 232.7674 Hz、最初の軸モード、$\eta_Z=0.0511796$ |

### 限界

- 継手と拘束は理想化した剛で線形のもので、フレームの部材は偏心とせん断変形を省いています。
- 振動数はメッシュ、境界条件の仮定、簡略化した質量配分に依存し、部材の断面がなければ低めに出る傾向があります。
- 検証に使った板の定数（$\lambda^2=35.99$ と $3.494$）は記憶から取ったもので、文献では独立に確かめていません。

### 検証とソース

`modal_fem/tests/plates.rs` は、単純支持の一次モードを modal_estimate の閉じた式 $f_{11}$ と比べ（既定のメッシュで 2 %）、一次モードの有効質量を連続体の値 $64/\pi^4$ と比べます。実装は[FEM の解析](../../../crates/lib/analysis/src/structure/modal_fem.rs)、[メッシュ](../../../crates/lib/analysis/src/structure/modal_fem/mesh.rs)です。

## structure.launch_fit 打ち上げ適合

### 何に答えるか

打ち上げ時の形態は質量、収納時の外形、全体の最低固有振動数の制約を満たすかを調べます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 打ち上げの選択、質量 | 打ち上げ時の質量 (8) | 打ち上げ時の質量 $M_{\mathrm{launch}}$ | `mass` |
| 外形、質量の上限 | 外形の幅 (8) | 幅 $S_d$ | `envelope:<axis>` |
| 振動数の下限、モード | 余裕 (8) | 振動数 $f_d$ | `frequency:<direction>` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 打ち上げの選択 | — | — | `conditions.launch.launcher`、`conditions.launch.dispenser`、`conditions.launch.configuration` | 打ち上げ機かディスペンサーが必須 |
| 質量と成長余裕 | $M_i,g_i,M_{\mathrm{prop}}$ | kg, 1, kg | `mass`、`count`、成熟度と `budget/policy.toml` の `[growth]`、`propulsion.propellant` の搭載推薬（`propellant_mass` を書いてあればその量） | 該当しなければ成長余裕 0、推進系がなければ推薬 0 kg |
| 質量の能力 | $M_{\mathrm{lim}}$ | kg | `max_payload_mass`、質量バジェットの要求、該当する `payload_mass_by_c3` | 上限か曲線があるときだけ比較 |
| 外形 | $L_d,S_d$ | m | `launch_envelope`、部品の `size` と配置、または根の箱 | 上限は任意。判定するときは測れる寸法が必須 |
| 振動数の下限と根拠 | $f_{\mathrm{req}},f_d$ | Hz | `min_frequency_lateral`、`min_frequency_axial`、検証の要求、FEM と modal_estimate | 方向ごとに任意 |

### 式

質量バジェットには乾燥部品の成長余裕と、成長余裕なしの搭載推薬が入ります。外形は、有効な形態で `size` を持つすべての部品の、機体軸に平行な外接の箱です（なければ根の部品の `size`）。回転せずに軸ごとに、長さとして比べます。外形や基本の振動数の下限は、ディスペンサーの属性が打ち上げ機より優先します。各上限は要求から来ることもあり、最も厳しいものが適用されます。質量は最小のもの、振動数は最大のものです。出発を打ち上げ機が受け持つ日付つきの遷移では、出発時の特性エネルギー $C_3$（m²/s²）での搭載能力の曲線を使えます。曲線は区分線形に読みます（最後の点を超えると 0 kg で、能力を超える出発と印を付けます）。搭載推薬は打ち上げ機が受け持つ噴射を含まず、システム余裕は打ち上げの上限を下げません。

$M_{\mathrm{launch}}$ は、成長余裕と推薬を含む質量（kg）です。軸 $d$ について、$x_{\min,d},x_{\max,d}$ は使ったすべての箱の角の端で、$S_d$ はその幅（m）です。余裕は無次元です。

```math
\begin{aligned}
M_{\mathrm{launch}} &= \sum_i M_i(1+g_i)+M_{\mathrm{prop}},\quad S_d=x_{\max,d}-x_{\min,d},\\
M_{\mathrm{mass}}&=M_{\mathrm{lim}}/M_{\mathrm{launch}}-1,\quad
M_{\mathrm{size},d}=L_d/S_d-1,\quad
M_{\mathrm{freq},d}=f_d/f_{\mathrm{req}}-1.
\end{aligned}\tag{8}
```

**振動数の根拠。** FEM に 12 モードを求めさせ、modal_estimate も実行します。方向ごとに、FEM の最も低い全体モードを最優先し、次に機体全体の梁の見積もりを使います（設計からの射影は梁を与えません）。板のモードは局所です。どちらもなければ、下限に届く有効な FEM の探索の上端を使います。スツルム数で、返した最大の振動数より下に取りこぼしたモードがないことを確かめているからです。それもなければ、未検証の警告を出します。

```mermaid
flowchart TD
    A[Resolve launch selection and configuration] --> B[Check mass and capability]
    A --> C[Check stowed envelope]
    A --> D[Compute FEM and simple estimates]
    D --> E{Global mode in direction?}
    E -- Yes --> F[Compare FEM or beam frequency]
    E -- No --> G{Search reaches limit?}
    G -- Yes --> H[Pass by lower bound]
    G -- No --> I[Warn that frequency is unverified]
    B --> J[Report checks and sources]
    C --> J
    F --> J
    H --> J
    I --> J
```

*打ち上げ適合は 3 つの制約を独立に判定し、各振動数の検査の根拠を記録します。*

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `mass` | kg, m²/s², 1 | 素の質量と打ち上げ時の質量、選んだ上限、余裕、能力のデータ |
| `envelope` | m, 1 | 寸法、許容値、余裕、端を決める部品、中心のずれ |
| `frequencies` | Hz, 1 | 見積もりか探索の上端、出所、余裕 |
| そのほかの出力 | — | `envelope_source`、`unavailable`、`checks`。`fune analyze structure.launch_fit --json` を参照 |

### 検査と判定

| 検査 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `mass` | $M_{\mathrm{mass}}$ | 負、または能力の曲線を超える | — |
| `envelope:<axis>` | $M_{\mathrm{size},d}$ | 負 | — |
| `frequency:<direction>` | $M_{\mathrm{freq},d}$ | 負 | 探索が得られない、または不十分 |

余裕が 0 以上なら `ok` です。局所モードと、符号つきの外形の中心のずれは診断用です。検査を 1 つも作れなければ、解析は入力エラーを返します。

### 計算例

`fune -C target-wt/structure-demo analyze structure.launch_fit --json` を実行します。`STOWED` で、質量の上限は 14 kg（ディスペンサー）と 12 kg（要求 `R_MASS`）で、小さいほうが適用されます。振動数の下限はディスペンサーの値（45 Hz と 90 Hz）と要求のうち大きいほうで、どちらも FEM が根拠です。

| 量 | 式 | 値 |
|---|---|---|
| $\sum M_i(1+g_i)$、搭載推薬 | (8) | 6.2349 kg、0.06721868 kg |
| $M_{\mathrm{launch}}$ | (8) | 6.30211868 kg（素の質量は 5.61521868 kg） |
| $M_{\mathrm{mass}}$ | (8) | $12/6.302118682-1=0.904121551$ |
| $X$ 方向の幅 $S_X$ | (8) | `SS_MX` の $x=-0.0565$ m から折り畳んだ `SAP_PY` の $x=0.0602$ m まで 0.1167 m |
| 外形と許容値 | (8) | $(0.1167,0.239,0.369)$ m に対して $(0.125,0.245,0.380)$ m |
| モード 2（横） | (8) | 158.2735 Hz、下限 50 Hz に対して $158.2735/50-1=2.1655$ |
| モード 4（軸） | (8) | 232.7674 Hz、下限 100 Hz に対するもの |

### 限界

- 外形の比較は幅を使うので、特定の接合面とのすき間、形状の細部、挿入経路は別の解析が必要です。
- 振動数の検査は支持とモードの分類に依存し、探索範囲から得る下界は見積もりではありません。
- スカラーの搭載質量の上限と能力の曲線は、選んだ入力条件だけを表します。

### 検証とソース

`launch_fit/tests.rs` は、手計算した適合（質量 $4\times1.2+2\times2+1.5=10.3$ kg、余裕 $11/10.3-1$）、成長余裕、推薬、曲線の補間、振動数の出所の優先順位、探索の上端を調べます。実装は[打ち上げ適合](../../../crates/lib/analysis/src/structure/launch_fit.rs)、[振動数の選択](../../../crates/lib/analysis/src/structure/launch_fit/frequency.rs)です。

## 参考文献

- A. W. Leissa, *Vibration of Plates*, 1969. [公開された報告書](https://ntrs.nasa.gov/citations/19700009156)
- S. P. Timoshenko, D. H. Young and W. Weaver Jr., *Vibration Problems in Engineering*, 4th edition, 1974.
- K. J. Bathe, *Finite Element Procedures*, 1996.
- T. J. R. Hughes, *The Finite Element Method: Linear Static and Dynamic Finite Element Analysis*, 1987（ライスナー・ミンドリン板と集中質量行列）
- K. J. Bathe and E. N. Dvorkin, "A four-node plate bending element based on Mindlin/Reissner plate theory and a mixed interpolation", *International Journal for Numerical Methods in Engineering* 21, 1985（MITC4）
