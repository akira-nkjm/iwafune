# 放射線解析

この解析群は、捕捉された陽子と電子がアルミニウムの遮蔽の内側にある部品に与える電離線量を見積もり、ミッション中に積算した線量を部品の許容線量と比べます。
概念設計の初期に、「高度 550 km の軌道で、この電子機器の箱にはどれだけの遮蔽が要るか」「部品の許容線量に対する余裕は正か」といった問いに答えます。

| ID | 目的 | 主な入力 | 主な出力 |
|---|---|---|---|
| `orbit.trapped_flux` | エネルギーしきい値ごとの軌道平均フラックス、ピークフラックス、ミッションのフルエンス | 地球周回軌道、ミッション期間、放射線帯のマップ | マップとエネルギーごとのフラックス、ピークフラックス、フルエンス |
| `orbit.trapped_dose` | 指定した厚さのアルミニウムの内側にあるシリコンの線量率 | 地球周回軌道、放射線帯のマップ、SHIELDOSE-2 の表 | 太陽活動の極小期と極大期の、厚さに対する線量率 |
| `orbit.total_dose` | 部品ごとのミッション線量と、許容線量に対する余裕 | フェーズ（期間と軌道）、部品の遮蔽厚さと許容線量 | 部品の線量、余裕、判定 |

環境モデルは NASA の AP-8（陽子）と AE-8（電子）の捕捉粒子モデルで、線量の換算には SHIELDOSE-2 を使います。どちらも静的な経験モデルです（[放射線解析の限界](#放射線解析の限界)を参照）。
データファイルはリポジトリに含まれません。`fune data fetch radiation` で入れるまで、解析は入力不足として報告します。背景とデータの出典は [trapped-radiation.md](../../trapped-radiation.md) にあります。

## 共通の前提

### 計算の流れ

```mermaid
flowchart LR
    A[Orbit samples, 1 day] --> B[ECEF position]
    B --> C[Field line trace: L and B/B0]
    C --> D[Map lookup: flux above E]
    D --> E[Time average: flux, fluence]
    E --> F[Differential spectrum]
    F --> G[SHIELDOSE-2: dose vs depth]
    G --> H[Part dose and margin]
```

*`orbit.trapped_flux` は時間平均で終わります。`orbit.trapped_dose` は線量曲線まで進みます。`orbit.total_dose` はその曲線をフェーズごとに使います。*

エポック、座標系、1 日のサンプル格子は[軌道解析の共通事項](orbit.md)で定めています。放射線解析は次の点を共有します。

- 軌道は 1 日分をサンプル化します（`daily_sampling`。期間は 86 400 s、刻みは最大 600 s で、デモの軌道では 30 s、サンプルは 2 881 点です）。ケースの β 角の上書きは、ほかの軌道解析と同じくサンプル化する軌道を変えます。
- 地磁気は地球に固定されているので、各サンプルはそのエポックで地球固定座標系（ECEF）へ回します。
- 地球周回軌道だけに対応します。1 日の平均がミッション全体を代表するとみなし、軌道の経年変化、季節、太陽周期は追いません。

各解析が必要とするデータは次のとおりです。

| 解析 | 放射線帯のマップ（`ap8min`、`ap8max`、`ae8min`、`ae8max`） | 旧来の磁場ファイル（`jensen_cain_1960`、`gsfc_1966`） | `shieldose2` | `igrf14` |
|---|---|---|---|---|
| `orbit.trapped_flux` | 要 | 要 | 不要 | 不要 |
| `orbit.trapped_dose` | 要 | 要 | 要 | 不要 |
| `orbit.total_dose` | 区間に独自の環境表がないときだけ要 | 同左 | 同左 | 不要 |

IGRF-14 のファイルはデータ群と一緒に入りますが、試験だけが使います。

### 地磁気

AP-8 と AE-8 は特定の地磁気モデルの座標 $(L, B/B_0)$ で作った表なので、同じ磁場から求めた座標で読む必要があります。そのため磁場は球面調和関数のモデル（Jensen–Cain のファイルでは 6 次、基準半径 6 371.2 km、重力場と同じ漸化式）で、iwafune のほかの解析が使う傾斜双極子ではありません。
マップごとに専用の磁場を、そのエポックに固定して使います（軌道のエポックは地球の自転を決めるだけです）。この組は SPENVIS と IRBEM が使うものと同じです。旧来のファイルは IGRF の符号の Schmidt 係数に換算し、GSFC 12/66 の係数は 2 次の永年変化項で 1970 年へ外挿します（2 階微分の $\tfrac12$ はファイルについての仮定です）。

| マップ | 粒子 | 太陽活動（マップのエポック） | 使う磁場 | 磁場のエポック |
|---|---|---|---|---|
| `ap8min` | 陽子 | 極小（1964） | Jensen & Cain | 1960.0 |
| `ap8max` | 陽子 | 極大（1970） | GSFC 12/66（外挿） | 1970.0 |
| `ae8min` | 電子 | 極小（1964） | Jensen & Cain | 1960.0 |
| `ae8max` | 電子 | 極大（1970） | Jensen & Cain | 1960.0 |

### 磁力線の追跡と McIlwain の L

点 P について、マップを引く殻パラメータ $L$ と比 $B/B_0$ を求めます。McIlwain（1961）に従い、P でミラーする粒子の第 2 断熱不変量 $I$ を、P の磁場の大きさ $B_m$ とともに磁力線に沿って積分し、中心双極子について定義した関数 $\mathcal F$ から $L$ を得ます。

![双極子の磁力線とミラー点](../../assets/figures/radiation-dipole.svg)

*強調した 2 つのミラー点の間の弧では $B\le B_m$ です。中心双極子では、$L$ は赤道面の距離を $a$ で割った値です。*

```math
I=\int_{\mathrm{mirror\ 1}}^{\mathrm{mirror\ 2}}\sqrt{1-\frac{B(s)}{B_m}}\;ds,\qquad
x=\frac{I^{3}B_m}{M},\qquad
L=\frac1a\left(\frac{\mathcal F\!\left(x^{1/3}\right)M}{B_m}\right)^{1/3} \tag{1}
```

$s$ は弧長、$a=6\,371\,200$ m は基準半径、$M=b_0a^3$ は双極子モーメントです。$\mathcal F$ は中心双極子の関係から数値で解きます（多項式の近似式ではありません。[磁力線の追跡のソース](../../../crates/lib/astro/src/geomag/lshell.rs)を参照）。
AP-8 と AE-8 は固定の $b_0=0.311653\times10^{-4}$ T を使うので、殻 $L$ の赤道面の磁場は $B_0=b_0/L^3$ で、マップの座標は $B/B_0=B_mL^3/b_0$ です（磁場自身の双極子強度は使いません）。
磁力線は DOP853 で P から最小点まで、さらに共役ミラー点までたどります。$16a$ の外の点、開いた磁力線、$\mathcal F$ の範囲外の $v$ には、$L$ が求まりません。
「$L$ なし」のサンプルはモデルの外で、フラックス 0 として数え、`samples_without_l` に報告します。デモの軌道では、磁力線が開く高緯度のサンプルの約 10.6 %（2 881 点のうち 306 点）です。

### 放射線帯のマップと引き方

マップは整数のファイル（NSSDC データセット PT-11B）で、エネルギーごとの $E$ を超える積分フラックスを、$L$ の節点の格子上の $B/B_0$ 方向の折れ線として持ちます。保存された増分ごとに $\log_{10}F$ が $1/4$ 下がり、最後の増分より先ではフラックス 0 です。

![放射線帯の座標での軌道サンプル](../../assets/figures/radiation-bl.svg)

*軌道サンプル $(L,B/B_0)$ はサブマップの 2 つの $L$ 節点の間にあります。各節点は $B/B_0$ 方向の折れ線です。*

引きは NSSDC RADBELT（`TRARA1`、`TRARA2`）の手順に単精度の演算まで従い、全方向の積分フラックス $F(>E)$ を cm⁻² s⁻¹ で返します。$E$ を挟む 2 つのエネルギーのそれぞれで、サンプルを挟む 2 つの $L$ 節点から $B/B_0$ 方向の補間した等高線を作り、$\log_{10}F$ を $E$ について線形に補間します（$\ln E$ についてではありません。両端では線形に外挿し、0 を下回りません）。
1 cm⁻² s⁻¹ 以下のフラックスは 0 と報告し、入力が有限でない場合、$L\le0$、$E\le0$ のときも 0 です。

## orbit.trapped_flux 捕捉粒子のフラックスとフルエンス

### 何に答えるか

この軌道で、各エネルギーしきい値を超える捕捉粒子が単位面積を毎秒平均して何個通るか、ピークがどれだけか、その平均がミッション中続くとフルエンスがどれだけになるかです。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 軌道サンプル | 磁力線の追跡 $L$、$B/B_0$ (1) | 平均フラックス $\bar F$ | — |
| マップ、組の磁場 | マップの引き | ピークフラックス $F_\mathrm{peak}$ | |
| ミッション期間 | 平均とフルエンス (2) | フルエンス $\Phi$ | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 軌道サンプル | $\mathbf r(t_i)$ | m | 有効な `[orbit]`（ケースの β 角を適用） | 必須 |
| ミッション期間 | $T$ | s | `input = "mission_duration"` の `at_least` 要求 | 必須 |
| 放射線帯のマップと組の磁場 | — | — | `fune data fetch radiation` | 導入が必要 |
| サンプルの期間と刻み | $S,\ \Delta t$ | s | `daily_sampling` | 共通の前提を参照 |

エネルギーしきい値は固定の一覧です。陽子は 0.1、0.5、1、2、5、10、20、30、50、100、200、400 MeV、電子は 0.04、0.1、0.25、0.5、1、1.5、2、3、4、5、6、7 MeV です。

### 式

AP-8 と AE-8 は $(L,B/B_0,E)$ の関数として、静的な全方向積分フラックスを与えます。粒子ごとに、太陽活動の極小期（エポック 1964）のマップと極大期（エポック 1970）のマップが 1 つずつあり、解析は 4 つすべてを報告します（陽子の極小、陽子の極大、電子の極小、電子の極大の順）。
軌道は 1 日分をサンプル化し、結果がミッション全体に成り立つと仮定します。

2 つの磁場のそれぞれで、すべてのサンプルの $(L,B/B_0)$ を追跡し、磁場に組むマップとしきい値ごとに、サンプル時刻 $t_i$ のフラックス $F_i$ を引きます。$L$ のないサンプルでは $F_i=0$ です。$S=t_N-t_0$ として次のとおりです。

```math
\bar F=\frac1S\sum_{i}\frac{(t_{i+1}-t_i)\,(F_i+F_{i+1})}{2},\qquad
\Phi=\bar F\,T,\qquad F_\mathrm{peak}=\max_i F_i \tag{2}
```

平均は台形則で求め、フルエンスは平均にミッション期間を掛け、0 でない割合は指示量 $[F_i>0]$ の台形則の平均です。
単位は、$F$ が m⁻² s⁻¹（マップの cm⁻² s⁻¹ に $10^{4}$ を掛けたもの）、$\Phi$ が m⁻² です。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `cases[].spectrum[].mean_flux`、`peak_flux` | m⁻² s⁻¹ | しきい値 `energy_mev` での $\bar F$ と $F_\mathrm{peak}$ |
| `cases[].spectrum[].fluence` | m⁻² | $\Phi$ |
| `cases[].spectrum[].time_fraction` | 1 | フラックスが 0 でない期間の割合 |
| `cases[].l_min`、`l_max`、`samples_without_l` | 1、1、個数 | $L$ の範囲と、モデルの外のサンプル数 |
| `used` | — | 期間、刻み、サンプル数、ミッション期間 |

CLI はフラックスを cm⁻² s⁻¹、フルエンスを cm⁻² で表示します。

### 検査と判定

判定はありません。マップ、磁場、ミッション期間のどれかがなければ、解析は入力不足になります。ミッション期間が正でない場合と、ほかの天体の周回軌道は誤りです。

### 計算例

デモの軌道は円軌道、高度 550 km、太陽同期（軌道傾斜角 97.6°）、エポック 2027-04-01 で、30 s 刻みの 2 881 サンプルです。ミッション期間は 31 557 600 s（ユリウス年 1 年）です。
`ap8min` の磁場は Jensen & Cain で、$L$ のないサンプルは 306 点、$L$ は 1.003 から 15.999 までです。`ap8max`（GSFC の磁場）では、$L$ のないサンプルが 309 点です。

| 量 | 式 | 値 |
|---|---|---|
| $\bar F$（0.1 MeV、`ap8min`） | (2) | 表示は 1193 cm⁻² s⁻¹。SI では 11 925 384.09 m⁻² s⁻¹（$=1192.54$ cm⁻² s⁻¹） |
| $F_\mathrm{peak}$ | (2) | 157 623 cm⁻² s⁻¹ |
| 0 でない時間の割合 | (2) | 14.6 % |
| $\Phi$ | (2) | $11\,925\,384.09\times31\,557\,600=3.76336501\times10^{14}$ m⁻² $=3.763\times10^{10}$ cm⁻² で、プログラムの $3.76\times10^{10}$ cm⁻² と一致します |

### 限界

- 結果は捕捉粒子だけを対象にし、1 日のサンプルに基づきます。磁気嵐、太陽周期の位相、磁場の永年変化、軌道の経年変化はモデル化していません。
- 陽子帯の大気のカットオフの近く（低い $L$ で $B/B_0$ が大きい領域）では、フラックスが $L$ と $B/B_0$ で大きく変わるので、座標の定義が結果に効きます（[trapped-radiation.md](../../trapped-radiation.md) を参照）。
- $L$ のないサンプルはフラックス 0 と数えるので、高緯度を通る軌道では平均が下がることがあります。

### 検証とソース

`orbit/trapped_flux/tests.rs` の `equatorial_circular_orbit_matches_hand_calculation` は、中心双極子の磁場と合成のマップで、$L=2$ の赤道円軌道が解析的なフラックス、$E$ についての線形補間、単位換算、フルエンス $=\bar F T$ を与えることを確かめます。`radiation/tests/nasa.rs` は、データが入っていれば、NASA のサンプル出力にある AE8MIN の積分フラックスの表（73 値、相対 $5\times10^{-4}$）を引きが再現することを確かめ、`geomag/lshell_tests.rs` は中心双極子で $L$ が赤道面の距離を $a$ で割った値に一致することを確かめます。
ソースは[解析](../../../crates/lib/analysis/src/orbit/trapped_flux.rs)、[磁力線の追跡と L](../../../crates/lib/astro/src/geomag/lshell.rs)、[引き](../../../crates/lib/astro/src/radiation/flux.rs)です。

## orbit.trapped_dose 捕捉粒子の線量と遮蔽の深さ

### 何に答えるか

アルミニウムの等価厚さの内側にあるシリコンの線量率を、捕捉陽子、捕捉電子、電子の制動放射に分けて、太陽活動の極小期と極大期について求めます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 軌道平均の $E$ 超えフラックス | 微分スペクトル (3) | 粒子別の線量率 $D(d)$ | `differential_spectrum` |
| SHIELDOSE-2 の表 | 板の線量の積分 (4) | 線量率の合計 | |
| 厚さの一覧、幾何 | 球の中心 (5) | 最悪ケースの表 | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 軌道サンプル | $\mathbf r(t_i)$ | m | 有効な `[orbit]` | 必須 |
| マップ、磁場、SHIELDOSE-2 の表 | — | — | `fune data fetch radiation` | 導入が必要 |
| 厚さの一覧 | $d$ | mm | 解析の入力 | 0.1、0.2、0.5、1、1.5、2、3、4、5、7、10、15、20 |
| 幾何、陽子の核相互作用 | — | — | 解析の入力 | `sphere_centre`、`none` |
| 検出器 | — | — | 固定 | シリコン |

厚さの一覧を与えるときは、正で厳密に増える値を 3 つ以上並べます。`geometry` は `sphere_centre`、`semi_infinite_slab`、`finite_slab` のどれかで、`nuclear` は `none`、`local`、`local_with_neutrons` のどれかです。

### 式

SHIELDOSE-2（Seltzer 1994）は、アルミニウム中の単色陽子と、電子およびその制動放射光子について、深さに対する線量を表にし、検出器の材料への比も持ちます。この方法はこれらの核をスペクトルで積分し、深さは面密度 $z=\rho_\mathrm{Al}\,d$（$\rho_\mathrm{Al}=2.70$ g/cm³）で表します。
幾何は、半無限の板と有限の板（どちらも片面から入射）と、球の中心（既定。中実の球の中心で、全方向から入射）です。

![板と球の遮蔽](../../assets/figures/radiation-shielding.svg)

*板は放射線が片面から入り、深さ $z$ の点の線量を取ります。球は半径 $d$ の中実の球の中心で、全方向から照射されます。*

マップの範囲で 1 桁あたり 25 点の対数等間隔の格子上で、軌道平均の積分フラックス $F_i$（$E_i$ を超える分、cm⁻² s⁻¹。引きと式 (2) の平均から得ます）を取ります。微分スペクトルは、隣り合う点の間のエネルギーあたりのフラックスを幾何平均のエネルギーに置きます。差分が正で有限な最初の連続区間だけを残し、残る微分の点が 3 点に満たなければ、その粒子の線量は 0 になります。

```math
j_i=\frac{F_i-F_{i+1}}{E_{i+1}-E_i},\qquad E_i^{*}=\sqrt{E_iE_{i+1}} \tag{3}
```

板の幾何では、面密度 $z$ での線量率は次のとおりです。$C=1.6021892\times10^{-10}$ Gy·g/MeV、$w(E,z)$ は線量の核（MeV·cm²/g、検出器比を含む）で、係数 $\tfrac14$ は全方向のフラックスを片面を通る横断率に直します。

```math
D_\mathrm{slab}(z)=\frac{C}{4}\int j(E)\,w(E,z)\,E\,d\ln E \tag{4}
```

積分は $\ln E$ について、$\ln j$ のスプラインから取った 1 001 個の対数等間隔のエネルギーで Simpson 則により行います。核 $w$ は陽子、電子、制動放射の表から得ます（粒子が深さ $z$ に届く前に止まるところでは 0 です）。
`none` は陽子の電離だけを使います。`local` は 2 番目の陽子の表を使い（核相互作用による減衰と、二次粒子のその場での付与）、`local_with_neutrons` は中性子の項を加えます。オプション 2 と 3 は、オプション 1 より試験が少なくなっています。

球は半無限の板の曲線から直進近似で導きます。SHIELDOSE-2 はこの値を「アルミニウムの球の中心の 1/2 線量」として片面の規格化のまま印刷するので、球全体の線量は印刷値の 2 倍です。

```math
D_\mathrm{half}(z)=D_\mathrm{semi}(z)\left(1-\frac{d\ln D_\mathrm{semi}}{d\ln z}\right),\qquad
D_\mathrm{sphere}=2\,D_\mathrm{half} \tag{5}
```

深さ 0 では $D_\mathrm{sphere}=\phi S$（フラックスと阻止能の積）です。解析が報告するのは球全体（`sphere_centre`）で、SHIELDOSE-2 の値をそのまま印刷するツールと比べるには、2 で割るか `semi_infinite_slab` を使います。
陽子、電子、制動放射の線量率を足します。太陽活動の極小期は `ap8min` と `ae8min`、極大期は `ap8max` と `ae8max` の組です。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `cases[]` | — | 太陽活動の極小期と極大期の 1 ケースずつ |
| `cases[].table[].shielding` | m | アルミニウムの等価厚さ $d$ |
| `cases[].table[].protons`、`electrons`、`bremsstrahlung`、`total` | Gy/s | シリコンの線量率。`total` はその和 |
| その他の出力 | | `used`（`fune analyze orbit.trapped_dose --json` を参照） |

`worst_case_table()` は、厚さごとに 2 つのケースの合計の大きい方を取り、正でなくなる最初の厚さで打ち切ります。`orbit.total_dose` がこの表を使います。

### 検査と判定

マップ、磁場、SHIELDOSE-2 のデータのどれかがなければ、解析は入力不足になります。正の差分の最初の連続区間が先頭より後から始まり、微分スペクトルが 2 点だけの場合、SHIELDOSE-2 は積分できません。除外した粒子の種類とマップを `differential_spectrum` の警告に示します。電子を除外すると、その制動放射も線量に含まれません。

### 計算例

軌道は上と同じで、既定の設定です。太陽活動の極小期（`ap8min`、`ae8min`）で、プログラムが表示する線量率は次のとおりです（Gy/yr）。

| アルミニウム | 陽子 | 電子 | 制動放射 | 合計 |
|---|---|---|---|---|
| 100 µm | 16.0 | 509 | 1.10 | 526 |
| 500 µm | 3.65 | 75.4 | 0.250 | 79.3 |
| 1.00 mm | 2.37 | 30.1 | 0.128 | 32.6 |
| 2.00 mm | 1.68 | 10.0 | 0.0632 | 11.8 |
| 5.00 mm | 1.22 | 0.774 | 0.0234 | 2.02 |
| 10.0 mm | 0.952 | 0.00777 | 0.0125 | 0.973 |

太陽活動の極大期（`ap8max`、`ae8max`）の 1.00 mm では、1.45、55.0、0.256、56.7 Gy/yr です。

| 量 | 式 | 値 |
|---|---|---|
| 1 mm（$z=0.270$ g/cm²）の合計（極小期） | (4) | $7.5012562\times10^{-8}+9.5497309\times10^{-7}+4.0582473\times10^{-9}=1.0340439\times10^{-6}$ Gy/s で、表示される `total`。$\times31\,557\,600=32.63$ Gy/yr |
| 極大期と極小期の比較 | — | 1 mm では極大期の合計（$1.7975695\times10^{-6}$ Gy/s）が極小期の合計を超えます。7 mm では極小期（$3.8831728\times10^{-8}$ Gy/s）が極大期（$3.0198972\times10^{-8}$ Gy/s）を超えます |

浅いところでは電子が支配的で、約 15 mm より厚いところでは電子が消えるので、どちらのケースが悪いかは深さで変わります。

### 限界

- 対象は捕捉陽子、捕捉電子、制動放射だけです。太陽高エネルギー粒子、銀河宇宙線、はじき出し損傷、シングルイベント効果は含みません。
- 遮蔽は 3 つの単純な幾何のアルミニウムで、部品のまわりの実際の質量分布はモデル化していません。球の式は直進近似です。
- スペクトルは 1 日の軌道平均で、極小期と極大期のマップは磁場も異なります。

### 検証とソース

`orbit/trapped_dose/tests.rs` の `proton_dose_near_zero_depth_matches_the_integral_of_flux_times_stopping_power` は、合成の陽子マップで、ほぼ深さ 0 の線量が飛程の表から独立に計算した積分と 1.5 % 以内で一致することを確かめます。`radiation/shielding/tests.rs` は NBS TN 1116 の指数スペクトルの例（積分フラックス $2.2719\times10^{10}$、平均エネルギー 28.50006 MeV）を再現し、`radiation/shielding/tests/tn1116_electron.rs` はその電子の例の電子と制動放射の線量を、NISTIR 5477 が公開している SHIELDOSE と SHIELDOSE-2 の差の範囲で比べ、元の SHIELDOSE-2 のプログラムの出力とも照合します。
`two_positive_differential_points_after_the_first_interval_warn` は、合成した積分スペクトルで警告が出ることを確かめます。ソースは[解析](../../../crates/lib/analysis/src/orbit/trapped_dose.rs)、[スペクトルの準備](../../../crates/lib/analysis/src/orbit/trapped_dose/spectrum.rs)、[線量の積分と球](../../../crates/lib/astro/src/radiation/shielding/dose.rs)です。

## orbit.total_dose 総線量

### 何に答えるか

各部品がミッション中に、等価アルミニウム遮蔽の内側で受ける線量と、部品の総線量の許容が設計余裕を含めてその線量を覆うかどうかです。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| フェーズの軌道、期間 | 区間の線量率曲線 | 部品の線量 $D$ | `dose:<part>` |
| 部品の遮蔽 $d$ | 厚さでの線量率 | 余裕 $\mathcal R$ | `phases_left_out` |
| 許容線量、設計余裕 | 線量の和と余裕 (6) | | `environment_source` |

### 入力

部品は `shielding` か `tid_tolerance` を持つと解析の対象になります。曲線は `curve` 値（引数が厚さ、値が線量率。厚さは厳密に増え、線量率は正）で、たとえば `fune set conditions.orbit.dose_rate_by_shielding "0.5:400 1:120 2:30 (mm -> Gy/yr)"` と書きます（[model.md](../../model.md) を参照）。

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 区間の期間、線量率曲線 | $T_\ell$、$q_\ell(d)$ | s、Gy/s | フェーズの `duration`（なければ `mission_duration` の要求）、その区間の `[orbit]` の `dose_rate_by_shielding` | 使える区間が 1 つ以上で必須。計算した捕捉粒子の環境 |
| 部品の遮蔽、許容 | $d$、$D_\mathrm{tol}$ | m、Gy | 部品の属性 `shielding`（なければ `analysis.common.radiation.default_shielding`）、`tid_tolerance` | 部品の評価には遮蔽が必要。許容線量は任意で、指定する場合は有限かつ非負（書かれているのに読めない値、たとえば範囲、未知の単位、別の次元の単位は、許容がないのではなく入力不足）。線量率の曲線の引数と値の数が違えば入力不足 |
| 放射線の設計余裕（RDM） | $f$ | 1 | `analysis.common.radiation.design_margin` | 2.0（出力に記録） |

### 式

各部品は 1 つの等価厚さのアルミニウム球殻の内側にある点とみなし、線量率は区間ごとの厚さに対する線量率の曲線から得ます。
どれかのフェーズに `duration` があれば区間はフェーズで、なければ区間は 1 つで、設計の軌道のミッション期間全体です。独自の `[orbit]` を持つフェーズは独自の軌道と曲線を持ちます。区間ごとに次の順で決めます。

1. 書かれた `dose_rate_by_shielding` が常に優先します（`environment_source = user_table`）。
2. なければ、データが入っていて区間に期間があるとき、`orbit.trapped_dose` がその区間の軌道について既定の設定で曲線を計算します。厚さごとに太陽活動の極小期と極大期の合計の大きい方です（`computed_trapped`）。軌道のサンプルに使う、ケースに書かれた入力が読めないとき（たとえばケースの `beta` が質量の単位、`epoch` が日付でない）は入力不足で、それを除いた曲線は計算しません。区間自身の軌道の欄が書かれていないとき（たとえばフェーズの `[orbit]` に元期がない）は、この解析の入力不足にはしません。その区間だけ曲線がなく、ほかの区間の計算は続けます。同じ軌道の要求が同時に来ても、計算は 1 回です。
3. それもなければ区間は曲線を持たず、除外されます（`legs[].status` に `no_duration` か `no_environment` で載ります）。期間と曲線の両方を持つ区間が 1 つ以上必要です。

```mermaid
flowchart LR
    A[Phase orbit] --> B[orbit.trapped_dose]
    B --> D[Larger of min and max]
    E[User curve] --> F[Leg curve]
    D --> F
    F --> G[Rate at part thickness]
    G --> H[Rate times duration, sum]
    H --> I[Margin with RDM]
```

*利用者の曲線はその区間の計算した曲線に常に取って代わります。*

厚さ $d$ の部品の線量率 $q_\ell(d)$ は、厚さについて線形に、線量率について対数で補間します（中点では幾何平均で、外挿はしません）。

```math
D=\sum_{\ell}q_\ell(d)\,T_\ell,\qquad
\mathcal R=\frac{D_\mathrm{tol}}{f\,D}-1 \tag{6}
```

$D$ は部品の総線量（Gy）、$\mathcal R$ は余裕（解析に共通の比の余裕。$D=0$ のときは定義されません）です。曲線の厚さの範囲の外にある部品は評価しません（`outside_table`、または `no_shielding`）。余裕が最小の部品が `worst` です。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `parts[]` | m、Gy/s、Gy、1 | 遮蔽、区間ごとの線量率と線量（`phases`）、`total`、`tolerance`、`margin`、`verdict`、評価しなかった場合はその理由 |
| `legs[]` | s、Gy/s、Gy | フェーズ、状態、期間、環境の出どころ、基準の厚さでの線量率と線量 |
| その他の出力 | | `reference_shielding`、`worst`、`design_margin`（`fune analyze orbit.total_dose --json` を参照） |

### 検査と判定

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `dose:<part>` | $\mathcal R$ | $\mathcal R<0$ | 遮蔽も既定もない場合と、遮蔽が曲線の外にある場合（許容がなければ線量だけで判定なし） |
| `phases_left_out` | — | — | 除外した区間がある場合（総線量は下限になります） |
| `environment_source` | — | — | 含めた区間に計算した曲線がある場合（捕捉粒子だけで、下限になります） |

KPI は最小の余裕です。

### 計算例

標準のデモには `shielding` や `tid_tolerance` を持つ部品がないので、解析は入力不足（`<part>.tid_tolerance`）を報告します。この例ではデモの私的なコピーを CLI で次のように変更しました。

```text
fune set OBC.shielding "2.5 mm"
fune set OBC.tid_tolerance "100 Gy"
```

デモには、利用者の曲線を持たないフェーズが 3 つあります。高度 550 km の設計の軌道の `LEOP`（30 d）と `NOMINAL_OPS`（730 d）、高度 250 km の軌道の `DISPOSAL`（180 d）です。3 つとも計算した曲線を使い（`environment_source` の警告が出ます）、RDM は既定の 2 です。

| 量 | 式 | 値 |
|---|---|---|
| 2 mm と 3 mm（550 km、極大期）と 2.5 mm の線量率 | — | $6.3428862\times10^{-7}$ と $2.7794688\times10^{-7}$ Gy/s。幾何平均 $\sqrt{6.3428862\times10^{-7}\times2.7794688\times10^{-7}}=4.19879\times10^{-7}$ Gy/s で、2 つの区間についてプログラムが出す線量率（$4.198792\times10^{-7}$）です |
| `LEOP` の線量（2 592 000 s） | (6) | $4.198792\times10^{-7}$ Gy/s、1.08833 Gy |
| `NOMINAL_OPS` の線量（63 072 000 s） | (6) | $4.198792\times10^{-7}$ Gy/s、26.48262 Gy |
| `DISPOSAL` の線量（15 552 000 s） | (6) | $1.384739\times10^{-7}$ Gy/s（プログラム、2.5 mm）、2.15355 Gy |
| $D$ | (6) | $1.08833+26.48262+2.15355=29.7245$ Gy で、プログラムの総線量 29.7 Gy と一致します |
| $\mathcal R$ | (6) | $100/(2\times29.7245)-1=0.6821$（68.2 %）、判定は `ok` |

設計余裕を掛けると 59.4 Gy が必要です。曲線は捕捉粒子だけを対象にするので、この線量は下限です。

### 限界

- 計算した区間が扱うのは、捕捉粒子と SHIELDOSE-2 の二次粒子です。太陽高エネルギー陽子、銀河宇宙線、はじき出し損傷、シングルイベント効果は扱いません。期間か曲線のない区間は除外されるので、総線量は下限になることがあります。
- 遮蔽は部品ごとに 1 つの等価アルミニウム厚さ（一様な球殻）です。
- 設計余裕は設計の入力で、環境は静的です（放射線帯の変化も、嵐もありません）。

### 検証とソース

`orbit/total_dose/tests.rs` は、線量率と期間の積および $D_\mathrm{tol}/(fD)-1$（10 Gy/yr を 2 年、許容 100 Gy、RDM 2 で 1.5）と、対数線形の中点（`the_table_is_read_log_linearly_and_not_extrapolated`。1 mm で 100、3 mm で 4 Gy/yr なら 2 mm で 20 Gy/yr）を確かめます。
ソースは[解析](../../../crates/lib/analysis/src/orbit/total_dose.rs)、[検査](../../../crates/lib/analysis/src/orbit/total_dose/checks.rs)、[表の補間](../../../crates/lib/astro/src/math/table.rs)です。

## 放射線解析の限界

- モデルは静的です。粒子ごとに、太陽活動の極小期（1964）のマップと極大期（1970）のマップが 1 つずつあり、太陽周期の位相、磁気嵐による変動、磁場の永年変化はありません。
- 太陽高エネルギー陽子と銀河宇宙線は含みません。環境の時間変化も含みません。
- AE-8 は外帯と最新の観測に対して不正確なことが知られています。AP-8 は、南大西洋異常域で太陽活動の極大期の低エネルギー陽子フラックスを過大評価することが知られています（[trapped-radiation.md](../../trapped-radiation.md)）。数値は概念設計向けです。
- はじき出し損傷とシングルイベント効果は計算しません。

## 参考文献

- C. E. McIlwain, *Coordinates for Mapping the Distribution of Magnetically Trapped Particles*, J. Geophys. Res., 1961. [Paper](https://doi.org/10.1029/JZ066i011p03681)
- D. M. Sawyer and J. I. Vette, *AP-8 Trapped Proton Environment for Solar Maximum and Solar Minimum*, NSSDC/WDC-A-R&S 76-06, 1976.
- J. I. Vette, *The AE-8 Trapped Electron Model Environment*, NSSDC/WDC-A-R&S 91-24, 1991.
- D. C. Jensen and J. C. Cain, *An interim geomagnetic field*, J. Geophys. Res., 1962 (the 1960 coefficients).
- J. C. Cain, W. Hendricks, R. A. Langel and W. V. Hudson, *A proposed model for the International Geomagnetic Reference Field – 1965*, J. Geomag. Geoelectr., 1967 (GSFC 12/66).
- S. Chapman and J. Bartels, *Geomagnetism*, Oxford University Press, 1940 (Gauss functions).
- S. M. Seltzer, *Updated Calculations for Routine Space-Shielding Radiation Dose Estimates: SHIELDOSE-2*, NISTIR 5477, 1994. [Report](https://nvlpubs.nist.gov/nistpubs/Legacy/IR/nistir5477.pdf)
- S. M. Seltzer, *SHIELDOSE: A Computer Code for Space-Shielding Radiation Dose Calculations*, NBS Technical Note 1116, 1980.
- [捕捉放射線のモデルとデータのノート](../../trapped-radiation.md)
