# 熱解析

放熱面やヒータの大きさを決め、部品の温度限度を確かめ、日照と蝕を通したときの温度の振れ幅を見積もるために使います。

| 解析 | 目的 | 主な入力 | 主な出力 |
|---|---|---|---|
| `thermal.steady` | 各環境条件での平衡温度を求めます | 熱ネットワーク、表面の光学特性、軌道、姿勢、モード | 節点温度、ヒータのデューティ、ケース間の包絡 |
| `thermal.transient` | 選んだ 1 つの条件で温度の時間変化を追います | 同じ熱ネットワーク、軌道履歴、初期温度 | 温度履歴、極値、ヒータの切り替え |

## 共通の前提

### 座標系と符号

面の法線と光の向きは機体座標系で表します。法線は外向きで、太陽ベクトル $\hat{\mathbf s}$ は太陽へ向かい、ナディア方向は中心天体へ向かいます。節点へ入る熱流を正とし、4 乗の量にはケルビンの絶対温度を使います。

### 軌道、姿勢、ケース

どちらの解析も選んだ軌道から機体の状態（位置、太陽方向、日照率、姿勢）の時系列を作ります。姿勢は熱条件のモードに対応する `analysis.aocs.law.<mode>` か、フェーズの `law.<mode>` で上書きした則から決まります。熱モードがないときは、適用できる姿勢則が 1 つだけ必要です。軌道と姿勢の共通の入力は、[設計モデル](../../model.md#51-condition-selection-for-analysis-cases)と[電源解析](power.md)を参照してください。

日照率 $f_\odot$ は全日照で 1、本影で 0 です。中心天体の円錐影モデルで求め、半影では連続的に変わります（Montenbruck と Gill）。衛星を中心天体とする軌道では、その天体の親の天体（月周回なら地球。月食）の円錐影との小さいほうを、各サンプルの時刻で求めます。中心天体が太陽のときは蝕がなく、$f_\odot = 1$ です。

熱条件は `analysis/thermal.toml` の `[case.<id>]` 表 1 つです。表には環境の値（`solar_flux`、`albedo`、`planet_ir`、任意の `preset`）、`mode`、任意の `beta` を書きます。モードが姿勢とモード平均の発熱を決めます。β 角（軌道面に対する太陽の仰角）は、軌道要素で与えた軌道で解析ケースの β を上書きします。高温と低温を区別するものはこれ以外になく、高温条件は強い入熱と発熱の多いモード、低温条件やセーフモード条件は弱い入熱と少ない発熱と長い蝕の組み合わせです。`thermal.steady` は全条件を解き、`thermal.transient` は解析ケースの `thermal_case` で選んだ 1 条件を解きます。選んだ形態が部品の箱の位置を決め、この箱から遮蔽、接触面積、向き合う面の形態係数、空洞の幾何を求めます。

### 等温節点のネットワーク

![部品を集約した節点と、セル節点に分けた板](../../assets/figures/thermal-nodes.svg)

*節点は、1 つの温度を持つ部品または部品の集まりです。板は格子状のセル節点に分けられます。*

- 部品と節点の対応: `analysis/thermal.toml` の `[nodes]` に書かない部品は部品と同じ名前の節点を 1 つずつ持ちます。書いた部品はその節点にだけ属します。節点名は書いていない部品の ID と同じにできません。
- 集約: 節点の熱容量は $C_i=\sum_p N_p m_p c_p$ で、$N_p$ は員数、$m_p$ は 1 台の質量、$c_p$ は比熱です。自由節点の熱容量は正でなければなりません。`[nodes]` に挙げていない質量 0 の部品は、取付先の部品の節点にまとめます（取付の連鎖をたどって、熱容量が正の最初の節点に入れます）。外面、取付の結合、発熱も一緒に動くので、熱収支は同じ発熱を親に書いたときと同じになり、`fune check` はまとめた部品ごとに通知 `thermal.massless_lumped` を示します。まとめる先の取付先が無い質量 0 の部品には `fune check` が警告 `thermal.zero_capacity` を示し、どちらの解析も不足入力 `<part>.mass` として報告します。
- 分割した板: `[subdivide.<part>]` に `u` と `v` を書くと、1 つの部品が `PART[i,j]`（添字は 0 から）という名のセル節点の一様な格子に分かれます。格子は箱の長い 2 辺の平面にあり、最も薄い辺が法線です。面内の軸は法線から巡回順に決まります。法線が $x$ なら $(u,v)=(y,z)$、$y$ なら $(z,x)$、$z$ なら $(x,y)$ です。セルの扱いは `thermal.steady` の式にあります。

![外面節点と内部節点の、伝導と放射の結合、環境入熱、放熱](../../assets/figures/thermal-network.svg)

*外面の節点は環境から熱を吸収し、宇宙へ放射します。どちらの節点も内部発熱を受け、結合を通して熱を交換します。*

## thermal.steady 定常熱解析

### 何に答えるか

軌道平均の入熱のもとで、各節点がどの温度に落ち着くか、また下側の設定温度を保つのにヒータ電力がどれだけ要るかを求めます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| ネットワーク、表面の光学特性 | 節点の熱収支 (1) | 節点温度 $T_i$ | `range_low:<node>:<kind>` |
| 軌道、姿勢、環境 | 面の入熱 (2)、露出 (3) | ヒータ電力とデューティ | `range_high:<node>:<kind>` |
| 発熱、ヒータ | 余裕 (4) | ケース間の包絡 | `heater:<part>` |
| 温度限度、余裕の方針 | | | `shadow_loss` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 節点、質量、員数、比熱 | $i,m_p,N_p,c_p$ | —、kg、1、J/(kg·K) | `analysis.thermal.nodes.<node>`、`mass`、`count`、`specific_heat` | 1 部品 1 節点。質量は必須、1、900 |
| 板のセル、熱伝導率 | $n_u,n_v,k$ | 1、1、W/(m·K) | `analysis.thermal.subdivide.<part>.u`、`.v`、`size`、`material`、`analysis.structure.material.<name>.thermal_conductivity` | 分割しない。分割するときはすべて必須 |
| 面積、外向き法線、光学特性 | $A,\hat{\mathbf n},\alpha,\epsilon$ | m²、1、1、1 | `area`、`normal`、`count`、`absorptivity`、`emissivity`。または `analysis.thermal.surface.<part>.<coating>` と `analysis.thermal.coating.<coating>.absorptivity`、`.emissivity` | 外面では必須 |
| 箱による遮蔽 | $\ell,c,F_{ab},e$ | 1 | `analysis.thermal.shadowing`、部品の `size` と配置 | 箱があれば有効 |
| 外面と影の箱の関節 | $\theta$ | rad | 外面か影の箱を持つ部品、または取付の祖先の `[joint]` | 省略時は書かれた姿勢 |
| 伝導 | $G_{ij},h$ | W/K、W/(m²·K) | `analysis.thermal.contact_conductance`、`.conductive.<node>.<node>`、`.contact_conductance_per_area` | 取付の値は必須、ほかは任意 |
| 放射の交換 | $E_{ij}$ | m² | `analysis.thermal.radiative_coupling`、`.radiative.<node>.<node>`、`.enclosure.emissivity`、`.view_factors.emissivity` | 書かなければなし |
| 環境 | $S,a,I,\beta$ | W/m²、1、W/m²、rad | `analysis.thermal.case.<id>.solar_flux`、`.albedo`、`.planet_ir`、`.beta`、`.preset`、軌道、モードの姿勢 | 条件と軌道は必須 |
| 発熱 | $\bar P_p,\bar P_{\mathrm{RF},p},f_p$ | W、W、1（% で表示） | `analysis.thermal.case.<id>.mode`、状態ごとの `power`、`rf_output`、`heat_fraction`、`analysis.thermal.heat_node.<part>` | RF は 0 W。熱は部品の節点へ |
| サーモスタット | $T_{\mathrm{on}},T_{\mathrm{off}},P_{\max}$ | K、K、W | ヒータの `setpoint`（`{ min, max }`）、オン状態の `power`、`count` | `setpoint` がなければ通常の負荷 |
| 温度限度 | $L,U$ | K | `temp_survival`、`temp_op`、`temp_perf`、`range_low:<node>:<kind>` と `range_high:<node>:<kind>` への要求 | なければ判定しない |
| 余裕の方針、その他 | $u,b,T_{\mathrm{space}}$ | K | `analysis.thermal.margin.uncertainty`、`.warning_band`。ライブラリ: 宇宙の温度、デューティ警告 | 0、5、3 K。デューティ警告 0.8 |

プリセットは強制項だけを与え、書いた値が優先します。強度は地球と月に、アルベドと赤外は地球だけに効きます。プリセットがないときの地球はアルベド 0.30、赤外 237 W/m² で、月はアルベド 0.12 です。ほかの惑星では `albedo` と `planet_ir` を書く必要があり、プリセットを使うときは `solar_flux` も要ります。

| プリセット | 太陽光強度 (W/m²) | 地球のアルベド | 地球の赤外 (W/m²) |
|---|---:|---:|---:|
| `hot` | 1414 | 0.35 | 258 |
| `cold`、`safe_mode` | 1322 | 0.25 | 217 |

### 式

モデルは等温節点の集中定数ネットワークです。熱は環境、発熱、ヒータから入り、伝導と放射で節点の間を移り、宇宙へ出ます。入力を 1 軌道で平均し、条件ごとに熱収支を 1 回解きます（ニュートン法）。

**節点の熱収支。** $C_i$ は熱容量（J/K）、$G_{ij}$（W/K）と $E_{ij}$（m²）は対称な伝導と放射の結合、$A_s e_s$ は面 $s$ の露出面積、$\sigma=5.670374419\times10^{-8}$ W/(m²·K⁴) です。定常では $H_i=0$ とします。

```math
\begin{aligned}
C_i &= \sum_p N_p m_p c_p,\\
C_i\frac{dT_i}{dt} &= H_i = Q_{\mathrm{ext},i}+Q_{\mathrm{int},i}+Q_{\mathrm{htr},i}
+\sum_j G_{ij}(T_j-T_i)
+\sigma\sum_j E_{ij}(T_j^4-T_i^4)
-\sigma\sum_s \epsilon_s A_s e_s(T_i^4-T_{\mathrm{space}}^4),
\end{aligned}\tag{1}
```

**面の入熱。** $Q_{\mathrm{ext},i}=\sum_s Q_s$、$[x]_+=\max(0,x)$、$\hat{\mathbf r}$ は惑星の中心から宇宙機へ向かう単位ベクトル、$F_{\mathrm{body}}$ は面の惑星への形態係数（Howell C-9）です。

```math
Q_s=A\left[\alpha S f_\odot [\hat{\mathbf n}\cdot\hat{\mathbf s}]_+\,\ell
+ e\,F_{\mathrm{body}}\bigl(\alpha S a[\hat{\mathbf r}\cdot\hat{\mathbf s}]_+ + \epsilon I\bigr)\right].
\tag{2}
```

強度は書いた値かプリセットの $S$、または $S_1(\mathrm{AU}/d)^2$（$S_1=1361$ W/m²）です。アルベドは、惑星の照らされた部分の代わりに直下点の太陽天頂角の余弦を使います。月の $I$ は、昼側の再放射 $(1-a)S[\hat{\mathbf r}\cdot\hat{\mathbf s}]_+$ と、夜側の下限 $0.95\sigma(100\ \mathrm{K})^4\approx5.39$ W/m² の大きいほうです。デモの軌道（550 km）では、ナディアを向く面で $F_{\mathrm{body}}=(6378.137/6928.137)^2=0.8475$ です。

**数えるもの。** 熱源として数えるのは太陽と中心天体だけです。月の親天体（地球）の影は日照割合には効きますが、親天体自身の赤外と反射光は足しません。つまり月周回では地球を数えません。地球と月の平均距離（$d=384\,400$ km）での遠方の球の形態係数は $(R_E/d)^2=2.75\times10^{-4}$ なので、地球を向く面が受けるのは、赤外が $237\,(R_E/d)^2=0.065$ W/m²、地球が満ちているときのアルベドが $1361\cdot0.30\,(R_E/d)^2=0.112$ W/m²、合わせて 0.178 W/m² です。これは直達の太陽光（1361 W/m²）の $1.3\times10^{-4}$ で、高度 100 km で直下を向く面が受ける月自身の項（高温の昼側で約 1264 W/m²）の $1.4\times10^{-4}$ です。月の夜側で月自身の赤外が $0.95\sigma(100\ \mathrm{K})^4\cdot0.894=4.8$ W/m² になるときにだけ 3.7 % に届きます。ほかに入熱のない面の平衡温度を動かす量は $q/(4\sigma T^3)$ で、200 K で約 0.1 K（150 K で 0.23 K）、既定の警告帯 5 K の 20〜50 分の 1 なので、2 つ目の熱流の計算を足す価値はなく、限界として書いています。本書の天体の表で赤外を出す親天体は地球だけで、ほかの天体の親は太陽（直達の太陽光として数えています）です。地球と月の距離は ±5.5 % ほど変わり、これらの値は ±11 % ほど動きます。

![太陽光、惑星とその影、軌道上の機体と、直達日射、アルベド、赤外の経路](../../assets/figures/thermal-orbit-input.svg)

*直達日射は太陽方向と面の法線を使います。アルベドと赤外は惑星の形態係数（法線とナディアの角）を使い、アルベドはさらに直下点の太陽角を使います。*

外面の部品か取付の祖先に `[joint]` があると、直達日射・アルベド・惑星赤外は有効な形態の法線を関節の角度で回して求めます。固定角と太陽追尾の則・可動範囲は電源と共通です。連鎖では親から子の順に姿勢を合成します。太陽が軸に沿うときは前の出力サンプルの角度を保ちます。追尾角が定まらず、前のサンプルが無い場合（最初のサンプルや太陽方向の無い固定条件）は可動範囲内の初期角を使います。直達日射の影は、有効なら照らされる面と影を落とす箱を同じ角度で回して求めます。

**露出。** 面の熱は部品の箱が減らします。面の平面より前にある他の箱は太陽方向に影を落とし、接する箱は面を覆い、隙間をあけて平行に向き合う箱は視界の一部をさえぎります（形態係数 $F_{ab}$。足し合わせ、上限は 1）。箱がなければ $\ell=e=1$ です。

![外面にできる影、接触による覆い、向き合う箱](../../assets/figures/thermal-exposure.svg)

*面から離れた箱は太陽方向に影を落とします。接している箱は面の一部を覆います。隙間をあけて平行に向き合う箱は視界の一部をさえぎります。*

```math
\ell = 1-\frac{\left|\bigcup(\text{shadows}\cup\text{covers})\right|}{A},\qquad
c=\frac{\left|\bigcup\text{covers}\right|}{A},\qquad
e=(1-c)\Bigl(1-\min\bigl(1,\textstyle\sum_b F_{ab}\bigr)\Bigr).\tag{3}
```

$|\cdot|$ は面積（m²）です。矩形と惑星の形態係数、空洞とエンクロージャの交換面積は、[形態係数](../../../crates/lib/astro/src/view_factor/rect.rs)、[惑星モデル](../../../crates/lib/analysis/src/thermal/planet.rs)、[エンクロージャ](../../../crates/lib/analysis/src/thermal/enclosure.rs)にあります。

**結合とヒータ。** 取付は書いた `contact_conductance` で伝導します（複数は足し合わせ、面積比例の設定では $hA_{\mathrm{contact}}$）。明示した節点対はそれを置き換えます（0 は切り離し）。分割した板のセルは $G=k\,t\,L_{\mathrm{edge}}/d_{ij}$ で伝導し、熱容量を等分します。交換面積 $E_{ij}$ は、最初に当てはまる源から決まります。明示した `radiative` の対、エンクロージャ、空洞の形態係数、`radiative_coupling` の順です。部品は `heat_fraction` を書いてあれば $f_p\bar P_p$、書いてなければ $\bar P_p-\bar P_{\mathrm{RF},p}$ を発熱します。

![設定温度の下限と上限の間にある節点温度と、ヒータの切り替え](../../assets/figures/thermal-heater.svg)

*サーモスタットのヒータは、$T_{\mathrm{on}}$ を下回るとオン、$T_{\mathrm{off}}$ を上回るとオフになり、その間は状態を保ちます。*

`setpoint` を持つ部品は、$P_{\max}=$ `count` × オン状態の電力のサーモスタットのヒータで、1 節点に多くても 1 つです。定常では、節点を $T_{\mathrm{on}}$ に保つ電力 $P$（$0\le P\le P_{\max}$）を出します。ヒータなしで節点が $T_{\mathrm{on}}$ 以上なら `off`、全電力でも足りなければ `saturated`、それ以外は `regulating` です。デューティは $P/P_{\max}$ です。

**余裕。** 節点の極値 $T_{\min},T_{\max}$、限度 $L,U$、不確かさ $u$、警告帯 $b$（K）から次のとおりです。定常では 1 ケースの中で $T_{\min}=T_{\max}$ です。

```math
M_{\mathrm{low}}=T_{\min}-L-u,\qquad M_{\mathrm{high}}=U-T_{\max}-u.\tag{4}
```

### 出力

| 項目 | 単位 | 意味 |
|---|---|---|
| `cases[].nodes` | K、W | 温度、吸収した外部電力、内部電力、範囲、判定 |
| `cases[].heaters` | W、K、1 | 熱容量、電力、デューティ、設定温度、状態 |
| `envelope`、`checks` | K | ケース間の節点の極値、判定 |
| そのほかの出力 | | `environment`、`couplings`、`shadowing`、`detail`（`--json` を参照） |

### 検査と判定

節点の各種類（保存、動作、性能）の範囲は、そのケースのモードで当てはまる部品の範囲の共通部分です。要求は範囲を狭められますが、広げられません。分割した板は最も高温と最も低温のセルで判定します。余裕が $b$ 以上なら `ok` です。

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `range_low:<node>:<kind>` | $M_{\mathrm{low}}$ (4)、最悪のケース | $<0$ | $<b$ |
| `range_high:<node>:<kind>` | $M_{\mathrm{high}}$ (4)、最悪のケース | $<0$ | $<b$ |
| `heater:<part>` | デューティ $P/P_{\max}$、最悪のケース | 飽和 | デューティ $>0.8$ |
| `shadow_loss` | 熱面のない部品がさえぎる熱 | — | $>2\,\%$ |

### 計算例

`fune -C <fixtures/demo-6u のコピー> analyze thermal.steady --json` を実行します。デモは取付 1 つあたり 0.5 W/K、取付で結ばれた対あたり 0.002 m² を書いています。`cold`（モード `SAFE`、1322 W/m²、アルベド 0.25、赤外 216 W/m²、β 0°、太陽指向、550 km）では、ニュートン法で平衡を求めます。`BAT`（3 W）は 293.15 K に調節され、隣は `BUS` が 271.48840 K、`PANEL_MZ` が 268.58095 K です。`PANEL_PZ` は $T=272.15207$ K で、外面を 1 つ（0.0226 m²、$\epsilon=0.85$、$e=1$）持ちます。

| 量 | 式 | 値 |
|---|---|---|
| `BAT` の `BUS`、`PANEL_MZ` への伝導: $0.05\,(271.48840-293.15)$、$0.03\,(268.58095-293.15)$ | (1) | −1.08308、−0.73707 W |
| `BAT` の `BUS` への放射: $\sigma\cdot0.002\,(271.48840^4-293.15^4)$ | (1) | −0.22144 W |
| `BAT` の合計。ヒータが供給する量 | (1) | 2.04159 W（プログラム 2.041589526 W、デューティ 0.680529842） |
| `PANEL_PZ` の `CAM`、`BUS` への伝導 | (1) | +4.989642、−0.331836 W |
| `PANEL_PZ` の `BUS`、`CAM` への放射、エンクロージャ放射 | (1) | +0.003129、+0.122396 W |
| `PANEL_PZ` の宇宙への放射: $0.85\,\sigma\cdot0.0226\,(T^4-3^4)$ | (1) | −5.975657 W |
| `PANEL_PZ` の吸収した外部入熱と、全項の合計 | (2) | +1.192327 W、0.000000 W |
| `hot` での `CAM`: $287.468467-278.15-5$（$u=5$ K） | (4) | 4.318467 K、`warning`（5 K 未満） |

### 限界

- 覆われた面と向き合う面、内部形態係数と外殻放射、伝導結合、GUI の熱画像の形状は書かれた姿勢を使います。覆いの領域は面の座標に固定します。`joint_pose` が関節を適用する範囲を示します。
- 軌道平均で温度の振れ幅は消えます（`thermal.transient` を参照）。
- 箱による近似は、傾いた遮蔽物を含みません。積み重なって向き合う箱は、さえぎりを多く見積もります。和を上限の 1 で打ち切った場合も、向き合う箱の一覧には和に含めた箱がすべて載ります。空洞モデルは第三の面での反射を省き、エンクロージャは内部の遮蔽物を無視します。
- アルベドは、見える円盤全体に直下点の太陽角 1 つを使います。プリセットは設計条件なので、ミッションと照らして確かめてください。
- 数えるのは中心天体のアルベドと赤外だけです。月周回では、地球の赤外と反射光（最大でも約 0.18 W/m²。「数えるもの」を参照）は入りません。
- 分割した板は厚さ方向の勾配を持ちません。

### 検証とソース

`thermal_validation_equilibrium.rs` が板と立方体を閉じた平衡と比べ、`thermal_validation_orbit.rs` がナディアを向く板を手計算と比べます。ソースは[定常解析](../../../crates/lib/analysis/src/thermal/steady.rs)、[軌道の入熱](../../../crates/lib/analysis/src/thermal/orbit_heat.rs)です。

`thermal_validation_joints.rs` は、追尾面の周回平均・固定角・惑星からの入熱・動く箱の影を手計算と照合し、蝕のある過渡解析の熱量保存を確かめます。

## thermal.transient 非定常熱解析

### 何に答えるか

要求した軌道の期間で、節点温度とヒータの状態がどう変わるか、サンプルした極値が温度限度にどこまで近づくかを求めます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| ネットワーク、軌道履歴 | 積分する節点の熱収支 (1) | 温度履歴 | `range_low:<node>:<kind>` |
| 初期温度、期間 | サーモスタットの切り替え | 極値 $T_{\min},T_{\max}$ | `range_high:<node>:<kind>` |
| ヒータの設定温度 | デューティと平均電力 (5) | デューティ $D$、平均電力 $\overline P$ | `heater:<part>` |
| | | 切り替え回数 | `shadow_loss`、`plate_step:<part>` |

### 入力

熱ネットワーク、幾何、光学特性、環境、発熱、限度、余裕は、[thermal.steady](#thermalsteady-定常熱解析)と同じです。

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 環境の選択 | — | — | `cases.<id>.thermal_case`、`analysis.common.default_case`、`analysis.thermal.case.<id>` | 条件が 1 つならそれ、そうでなければ必須 |
| 期間 | $t_{\mathrm{end}}$ | s | 軌道。ケースの `orbits`、なければ `analysis.thermal.orbits` | 3 周（太陽を回る周期軌道は 1 周）。一回限りの軌道は自分の期間 |
| 出力の間隔 | $\Delta t_{\mathrm{out}}$ | s | `analysis.thermal.time_step` | 30 s と 1 周期 / 200 の大きいほう |
| 初期温度 | $T_i(0)$ | K | `analysis.thermal.initial_temperature` | 軌道平均の定常解 |
| 積分器の設定 | — | 1、K、s | ライブラリの入力 `rel_tol`、`abs_tol`、`max_step` | $10^{-8}$、$10^{-6}$ K、制限なし |

### 式

設計は、選んだ条件のモードから熱のフェーズを 1 つ渡します（ライブラリは、自分のモードと長さを持つ繰り返しのフェーズも受け付け、長さの既定は 86 400 s です）。内部発熱は各フェーズで一定です。式 (2) の外部入熱は、積分器の中で試行時刻ごとに、その時刻の軌道、太陽、姿勢則、蝕、関節の姿勢から求めます。積分器は式 (1) を、Dormand–Prince 8(5,3) 法（DOP853。Hairer と Wanner）で、適応的な誤差制御のもとに進めます。基本格子に中心天体と親の天体の蝕の境界付近の時刻を足します。積分はフェーズの境界と、季節の解析と共通の幾何で求めた蝕の境界で分けます。

**サーモスタット。** ヒータはヒステリシスを持つバンバン制御で、モードはフェーズごとに読みます。有効なサーモスタットは、節点が $T_{\mathrm{on}}$ まで下がるとオンに、$T_{\mathrm{off}}$ まで上がるとオフになり、その間は状態を保ちます。節点が $T_{\mathrm{on}}$ より低い状態で始まるヒータはオンで始まり、不感帯の中ではオフで始まります。受け入れたステップごとに、イベントの余裕（オンのヒータは $T_{\mathrm{off}}-T_i$、オフのヒータは $T_i-T_{\mathrm{on}}$）を調べ、交差を稠密出力の二分法で見つけ、切り替えた状態から積分をやり直します。

**デューティと平均電力。** 定格の発熱 $P_{\mathrm{on}}$（W）、合計のオン時間 $t_{\mathrm{on}}$、シミュレーション時間 $t_{\mathrm{run}}$（s）のヒータでは次のとおりです。

```math
D=t_{\mathrm{on}}/t_{\mathrm{run}},\qquad \overline P=D\,P_{\mathrm{on}}.\tag{10}
```

実行は軌道平均の定常状態から始まるので、立ち上がりの過渡の大半は消え、要求した期間で終わります。周期定常の判定はないので、過渡が減衰したかは、続く軌道の対応するサンプルを比べて確かめます。極値は出力サンプルから、平均は台形則の時間平均から求めます。

### 出力

| 項目 | 単位 | 意味 |
|---|---|---|
| `series` | s、K、W | サンプル時刻、節点温度、吸収した外部熱の合計（`absorbed`）、ヒータ電力（`heater:<part>`） |
| `nodes` | K、s | サンプルでの最小、最大、時間平均、極値の時刻、範囲の判定 |
| `heaters` | 1、W、s | 全期間と最後の 1 周期のデューティ、平均電力、切り替え回数、最長のオン区間、飽和フラグ |
| `integration` | 1、K、s | 区間、受け入れ、棄却、イベントの数、右辺の評価回数、許容誤差 |
| `orbit_plane`、`shadowing`、`couplings`、任意の `detail` | m、1、W/K、m²、K | 軌道の表示用の幾何、遮蔽、結合の値、セルごとの極値と最終の場 |

### 検査と判定

範囲の判定は、サンプル列の極値で (4) を使い、範囲の選択は射影したすべてのフェーズのモードを含みます。

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `range_low:<node>:<kind>` | $M_{\mathrm{low}}$ (4) | $<0$ | $<b$ |
| `range_high:<node>:<kind>` | $M_{\mathrm{high}}$ (4) | $<0$ | $<b$ |
| `heater:<part>` | 最後の 1 周期のデューティ | 飽和: 最後に有効で、最後の 1 周期にオフの区間がなく、しばらくオンで、節点の最高温度が $T_{\mathrm{on}}$ を下回ったまま | 最後の 1 周期のデューティ $>0.8$ |
| `shadow_loss` | 定常解析と同じ。実際のサンプル間隔で時間平均 | — | $>2\,\%$ |
| `plate_step:<part>` | 分割した板の最小のセル時定数 $C_i/\sum_jG_{ij}$（伝導だけ） | — | $<0.1\,\Delta t_{\mathrm{out}}$（陽解法で小さなステップが多くなる） |

モードに関する設計の警告もそのまま適用されます。

### 計算例

`fune -C <fixtures/demo-6u のコピー> analyze thermal.transient --json` を実行します。デモは `hot_imaging`（条件 `hot`、モード `MISSION`）を選び、全節点を 293.15 K から始めて、5738.99 s の軌道を終了時刻 28694.964075 s まで伝播します。30 s の基本格子に蝕の境界付近のサンプルを足します。

| 量 | 式 | 値 |
|---|---|---|
| `HTR_BAT`（熱容量 3 W）の切り替え回数 | | 17 |
| `HTR_BAT` の全期間のデューティ、最後の軌道のデューティ | (5) | 0.3483121605、0.3611318339 |
| `HTR_BAT` の平均電力: $3\times0.3483121605$ | (5) | 1.044936482 W |
| `CAM` のサンプルでの最大 | | 297.541419 K（2640 s） |
| `CAM` の上側の余裕: $303.15-297.541419-5$（性能の上限 303.15 K、$u=5$ K） | (4) | 0.608581 K で `warning`（出力の `margin_high` の生の値は 5.608581 K） |

### 限界

- 出力サンプルの間にある温度のピークや、積分ステップ内で交差して戻ったヒータの切り替えは見逃すことがあります。
- 陰解法の積分器はないので、小さな熱容量への強い結合や細かく分割した板では、ステップが非常に小さくなります。
- 飽和したサーモスタットは、自分の帯を保てません。
- サーモスタットの熱的なデューティは、電力収支へ戻しません。

### 検証とソース

`thermal_validation_integration.rs` が非線形の放射冷却を厳密解と比べ、蝕への入りと出を解析的な幾何と比べ、`transient/heater_tests.rs` がヒステリシスのあるヒータの切り替え時刻とデューティを 1 次系の厳密解と比べます。主なソースは[非定常解析](../../../crates/lib/analysis/src/thermal/transient.rs)、[シミュレーション](../../../crates/lib/analysis/src/thermal/transient/simulate.rs)、[DOP853](../../../crates/lib/astro/src/ode/dop853.rs)です。

## 参考文献

- J. R. Howell, *A Catalog of Radiation Heat Transfer Configuration Factors*, 第 3 版（オンライン、C-9、C-11、C-14）。[thermalradiation.net](https://www.thermalradiation.net/calc/index.html)
- B. Gebhart, *A New Method for Calculating Radiant Exchanges*, 1959.
- A. K. Oppenheim, *Radiation Analysis by the Network Method*, 1956（空洞モデルの 2 面の交換の基になる灰色面の放射ネットワーク）
- O. Montenbruck and E. Gill, *Satellite Orbits: Models, Methods and Applications*, 2000（円錐影モデル）
- E. Hairer, S. P. Nørsett and G. Wanner, *Solving Ordinary Differential Equations I: Nonstiff Problems*, 第 2 版, 1993.
