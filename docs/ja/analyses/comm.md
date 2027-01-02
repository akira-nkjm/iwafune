# 通信の解析

通信の解析は無線回線とそれが運ぶデータについて三つの問いに答えます。回線は最悪の距離で十分な余裕を持って成立するか。地上局はいつ衛星と交信できるか。ダウンリンクは、衛星が生成して保存するデータを運べるか。データの生成と保存のモデルは指令・データ処理（CDH）が持つため、このページでは `cdh.data_budget` も扱います。

| ID | 目的 | 主な入力 | 主な出力 |
|---|---|---|---|
| `comm.link_budget` | 無線回線を見積もる | 周波数、利得、損失、軌道、データレート | 回線余裕、電力束密度、支持できるレート |
| `comm.visibility` | 地上局との交信区間を求める | 軌道、局の座標とマスク | パス、交信時間、空白時間 |
| `comm.data_throughput` | 送信量と生成量を比べる | パス、回線設定、1 日の生成量 | 送信可能量、送信量、未送信データ |
| `cdh.data_budget` | データ保存量を見積もる | 部品のレート、モードの割合、保持期間 | 1 日のデータ量、必要容量 |

## 共通の前提

**軌道。** 三つの通信解析は `conditions/orbit.toml` の軌道か、ケースに適用されるフェーズの軌道を読みます。衛星の状態は慣性系で伝播します。地上局に対しては地球中心の座標に直し（月や惑星を回る衛星は、その天体の位置を足します）、地球固定座標へ回転します。

**ケース。** 明示したケースはフェーズの軌道を選べます。`comm.visibility` と `comm.data_throughput` はケースの `epoch`（探索窓の開始）と `beta` も読みます。要素で与えた軌道では、`beta` が昇交点赤経を置き換えます。`comm.link_budget` はフェーズの軌道を使いますが、ケースの epoch と beta は使いません。回線設計と月周回の送信量の成立判定では、軌道の元期からミッション期間にわたって距離を求めます。送信量のパス探索にはケースの `epoch` と `beta` が効きます。

**地上局。** 地上局は `analysis.comm.stations` で選びます。リストが空か無ければ、`conditions/ground/` のすべての局を使います。局は測地緯度、経度、高度（既定は参照楕円体上 0 m）と最低仰角（マスク。既定 0 rad）で表します。

**余裕。** dB の余裕は差です。比の余裕は `能力 / 要求 − 1` です。判定と余裕の定義は[解析の入口のページ](index.md#結果の読み方)にあります。

## comm.link_budget 回線設計

### 何に答えるか

回線と地上局の組ごとに、最遠の距離で $E_b/N_0$ の余裕がどれだけ残るか。ダウンリンクでは、最近の距離で地表の電力束密度が限度に収まるか。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 送信電力、利得、損失 | 距離 (1) | 余裕 $M$ | `margin` |
| 周波数、ビットレート | リンク方程式 (2)〜(7) | 最大レート $R_\mathrm{max}$ | `pfd` |
| 軌道、仰角マスク | 電力束密度 (8) | 電力束密度 $F$ | `solar_conjunction` |

### 入力

`link` は `analysis.comm.link.<name>`、`band` は `conditions.ground.<ID>.link.<band>` です。損失は無次元の量です（数だけなら線形の比、`dB` は decibel の値）。長さなど別の単位で書いた損失は入力不足です。link とその帯域を持つ局の組が、結果の 1 行になります。

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 周波数、ビットレート | $f,R$ | Hz, bit/s | 周波数は送受信機の `frequency_*`。レートは `link.data_rate` | レートの省略時は下りに `data_rate_down`、上りに `data_rate_up` |
| 送信電力 | $P_\mathrm{tx}$ | W | 下り: 送受信機の `tx_power`。上り: `band.tx_power` | 必須 |
| アンテナ利得 | $G_\mathrm{tx},G_\mathrm{rx}$ | dBi | 衛星側: `antenna_gain`。地上側: `band.antenna_gain` | 必須 |
| 給電損失 | $L_\mathrm{tx},L_\mathrm{rx}$ | dB | `link.line_loss`, `band.line_loss` | 0 |
| 雑音温度 | $T$ | K | 下り: `band.noise_temperature`。上り: 送受信機 | 必須（G/T があれば不要） |
| 受信系の G/T | $\Gamma$ | dB/K | 下りのみ `band.g_over_t` | 任意 |
| そのほかの損失 | $L_\mathrm{extra}$ | dB | `link.atmospheric_loss`, `polarization_loss`, `pointing_loss`, `implementation_loss` の和 | 各 0（`station_tracking` の関節に載せたアンテナで `pointing_loss` を書かなければ (8a)） |
| 所要 $E_b/N_0$ | $Q_\mathrm{req}$ | dB | `link.ebn0_required` | 必須 |
| 要求余裕 | $M_\mathrm{req}$ | dB | `margin` の要求 | 3 |
| 軌道半径、天体半径 | $a,R_\mathrm{b}$ | m | 軌道と中心天体 | 軌道は必須 |
| 仰角マスク | $e$ | rad | 局の `min_elevation` | 0 |
| 占有帯域、基準帯域 | $B_\mathrm{occ},B_\mathrm{ref}$ | Hz | `link.occupied_bandwidth`, `link.pfd_reference_bandwidth` | 任意、4000 |
| 束密度の限度 | $F_\mathrm{lim}$ | dBW/m² | `pfd` の要求 | なし（判定しない） |

### 式

標準のリンク方程式です（Friis, 1946）。損失は設計が与える固定値で、解析は計算しません。例外は、関節が局へ向けるアンテナの指向損失 (8a) です。

**距離。** 地球周回では、仰角 $e$ での斜距離を使います。最遠はマスク仰角、最近は天頂（$d=h$）です。月を回る軌道では、局から衛星までの距離を期間内でサンプルします。使うのは衛星が局から見えるサンプル（仰角がマスク以上で、見通しが月にさえぎられない。`comm.visibility` と同じ）だけで、その最大と最小を使います。期間はミッション期間（無ければ 1 年）、刻みは次の地球中心の距離と同じです。期間中に一度も衛星が見えない局は接触がないので、その局の回線は地球中心の距離に戻ります（結果の `distance_model` が示します）。惑星や太陽を回る軌道と、高度を持たない軌道（状態ベクトル、ラグランジュ点）では、地球中心から衛星までの距離を期間内でサンプルし、最大と最小を使います。

```math
d(e)=\sqrt{(R_\mathrm{b}+h)^2-R_\mathrm{b}^2\cos^2 e}-R_\mathrm{b}\sin e,\qquad h=a-R_\mathrm{b}
\tag{1}
```

![局の水平線、仰角、斜距離](../../assets/figures/comm-slant-range.svg)

**余裕。** 最遠の距離 $d$ で評価します。$c$ は光速、$k$ はボルツマン定数です。

```math
\begin{align}
I &= 10\log_{10}P_\mathrm{tx}+G_\mathrm{tx}-L_\mathrm{tx} &&\tag{2}\\
L_\mathrm{fs} &= 20\log_{10}\!\left(4\pi d f/c\right) &&\tag{3}\\
L_\mathrm{extra} &= L_\mathrm{atm}+L_\mathrm{pol}+L_\mathrm{point}+L_\mathrm{impl} &&\tag{4}\\
\Gamma &= G_\mathrm{rx}-L_\mathrm{rx}-10\log_{10}T \quad \text{(unless G/T is given)} &&\tag{5}\\
N &= I-L_\mathrm{fs}-L_\mathrm{extra}+\Gamma-10\log_{10}k &&\tag{6}\\
Q &= N-10\log_{10}R,\qquad M=Q-Q_\mathrm{req} &&\tag{7}
\end{align}
```

**最大レートと電力束密度。** $F$ は最近の距離で、損失を引かない EIRP から求めます（最悪値）。

```math
R_\mathrm{max}=10^{(N-Q_\mathrm{req}-M_\mathrm{req})/10},\qquad
F=I-10\log_{10}(4\pi d^2)-10\log_{10}\max\!\left(1,\frac{B_\mathrm{occ}}{B_\mathrm{ref}}\right)
\tag{8}
```

**関節に載せたアンテナの指向損失。** 回線に `pointing_loss` を書かず、アンテナが `station_tracking` の則の関節（[model.md](../model.md) §7.12）に載っているときは、ボアサイトと局の方向のなす角の最大 $\psi$ から損失を求めます。数えるのは、1 日のサンプル（`comm.visibility` と同じ期間と刻み、ケースのモードの姿勢則）のうち、関節がその局を追っている間です。$\psi$ は、1 軸で届かない角度と、可動範囲の端で残る角度です。`max_rate` があるときは、接触の始めに局へ向き直す間を数えず、駆動が局に届く前に終わった接触は報告だけします。

```math
L_\mathrm{point}=12\left(\frac{\psi}{\theta_\mathrm{3dB}}\right)^2
\tag{8a}
```

$\theta_\mathrm{3dB}$ はアンテナの半値全幅 `beamwidth` で、その半分の角度で損失は 3 dB です。`pointing_loss` を書けば、その値をそのまま使います。

![デモのウォーターフォールで見るリンクの各項](../../assets/figures/comm-link-waterfall.svg)

*デモの S バンド下りの各項（dB）。合計が余裕 M の 5.95 dB です。*

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `slant_range`, `range_min` | m | 最遠と最近の距離 |
| `distance_model` | — | `earth_orbit`（斜距離）、`station_to_body`（月周回。見えている間の局からの距離）、`earth_to_body`（地球中心） |
| `eirp_dbw`, `fspl_db`, `extra_loss_db`, `g_over_t_dbk` | dBW, dB, dB, dB/K | $I$, $L_\mathrm{fs}$, $L_\mathrm{extra}$, $\Gamma$ |
| `c_over_n0_dbhz`, `eb_n0_db`, `margin_db` | dBHz, dB, dB | $N$, $Q$, $M$ |
| `max_data_rate`, `light_time` | bit/s, s | $R_\mathrm{max}$ と片道の光の伝搬時間 $d/c$ |
| `pfd_dbw_m2`, `pfd_margin_db` | dBW/m², dB | $F$ と限度までの余裕（下り） |
| `solar_conjunction` | rad, s | 太陽・地球・探査機の角の最小と、3° を下回る時間（地球周回以外） |

### 検査と判定

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `margin:<link>@<station>` | $M$ | $M<0$ | $M<M_\mathrm{req}$ |
| `pfd:<link>@<station>` | $F_\mathrm{lim}-F$ | 負 | 1 dB 未満 |
| `solar_conjunction` | 角の最小 / 3° − 1 | — | 3° 未満 |
| `pointing:<link>@<station>`（`station_tracking` の関節に載せたアンテナで、`pointing_loss` を書かないとき） | — | — | $\psi>\theta_\mathrm{3dB}/2$、駆動が届かない接触がある、または `boresight`・`beamwidth`・姿勢則が無いか、その局を追うことが無くて損失を数えない |

### 計算例

デモの `s_down`（S バンド下り、`TOKYO_GS`）: 2 W、6.5 dBi、2245 MHz、2 Mbit/s、給電損失 0.5 dB、そのほかの損失 3.4 dB、所要 9.6 dB、G/T 9 dB/K、マスク 10°、高度 550 km。

| 量 | 式 | 値 |
|---|---|---|
| $d$ | (1) | 1815.65 km |
| $I$ | (2) | 9.01 dBW |
| $L_\mathrm{fs}$ | (3) | 164.65 dB |
| $N$ | (6) | 78.56 dBHz |
| $Q$, $M$ | (7) | 15.55 dB、5.95 dB（要求 3 dB を上回り合格） |
| $R_\mathrm{max}$ | (8) | 3.94 Mbit/s |
| $F$（550 km） | (8) | −143.78 dBW/m²（限度 −135、余裕 8.78 dB） |

### 限界

- 斜距離は平均高度と 1 つのマスク角で求めます。離心率と地球の扁平は見ません。
- 月を回る軌道の距離は、衛星が見えている間の局からの距離です。地球中心までの距離との差は最大で地球の半径 6378 km で、月までの 356 000〜407 000 km に対して、自由空間損失で最大 20 log10(1 + 6378/356 000) = 0.15 dB です。惑星や太陽を回る軌道と、高度を持たない軌道では、距離は今も地球の中心までです（火星より遠くでは差が 0.01 % 以下）。極値はサンプルの極値で、刻みが真の最大を取りこぼす量は軌道半径の小さな割合です（100 km の月周回、1 年の刻みで約 70 km、距離の 0.02 %）。
- 距離は 1 日のパスではなく期間全体で、衛星が見えるサンプルについて取るので、最悪値は期間中で最も遠い見える時刻です。
- 周波数は送受信機の属性で設定します。
- 指向損失 (8a) は主ビームの軸の近くの放物線です。半値の外では目安です。1 日の最大の損失を最も遠い距離で足しますが、2 つが同じ時刻に起きるとは限りません。姿勢制御の指向誤差は含みません。
- 大気や降雨の変動、地上アンテナの追尾、干渉、太陽付近での雑音の上昇は対象外です。

### 検証とソース

`comm/pointing/tests.rs` は指向のずれを手計算で確かめます（関節の面の中の局、2° 外れた局、可動範囲の端）。`link_pointing.rs` は、書いた損失が勝つことと、2 つの解析が同じ損失を使うことを確かめます。`comm_link_rate.rs` は同じ送受信機の回線で、レート比による余裕の差を手計算と比べます。手計算との比較は `link_budget/tests.rs` の `hand_calculated_downlink` にあります。`link_budget/station_range_tests.rs` は、月周回の回線の距離が最大の距離の時刻での局から衛星までの距離に等しいこと（地球中心の距離との差は地球の半径以内）、自由空間損失が地球中心の値と 0.17 dB 未満しか違わないこと、月が一度も見えない局が戻ることを確かめます。実装は[リンク方程式](../../../crates/lib/analysis/src/comm/link.rs)と[回線設計](../../../crates/lib/analysis/src/comm/link_budget.rs)です。

## comm.visibility 地上局の可視

### 何に答えるか

衛星はいつ各局のマスクより上にあるか。交信はどれだけ続き、途切れはどれだけ続くか。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 軌道、窓 | 補間した状態 (2) | パス（AOS、LOS） | — |
| 局の位置、マスク | 仰角、掩蔽 (1) | 最大仰角 | |
| | | 交信時間、空白 | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 軌道、開始時刻、beta | — | epoch, rad | `conditions/orbit.toml` かフェーズの軌道。ケースの `epoch` と `beta` | 軌道は必須。開始は軌道の元期かケースの epoch |
| 緯度、経度 | $\phi,\lambda$ | rad | `conditions.ground.<ID>.latitude`, `conditions.ground.<ID>.longitude` | 必須 |
| 局の高度、マスク | $h_\mathrm{st},e_\mathrm{min}$ | m, rad | 局の `altitude`, `min_elevation` | 0 m, 0 rad |
| 窓と刻み | $T,\Delta t$ | s | 軌道から求める | $T=86400$ s（1 回限りの軌道でそれより短ければその長さ）、$\Delta t=\min(600,\max(30,T_\mathrm{cycle}/200))$ s |

### 式

局は参照楕円体（WGS84）の上、局の高度の位置にあり、局所の上方向は楕円体の法線です。衛星の仰角がマスク以上のとき、衛星は見えています。地球以外の天体を回る軌道では、その天体の球（赤道半径）が局から衛星までの線分と交わるとき、見通しも遮られます。屈折と地形はモデル化していません。

$\boldsymbol\rho$ は地球固定座標での衛星位置から局位置を引いたベクトル（m）、$\hat{\mathbf u}$ は局所の上方向です。掩蔽では、$d_\mathrm{seg}$ は遮る天体の中心から見通し線分までの最短距離、$R_\mathrm{b}$ はその半径、$d_\mathrm{b}$ は局から天体中心までの距離です（すべて m）。

```math
e=\arcsin\!\left(\operatorname{clamp}\!\left(\frac{\boldsymbol\rho\cdot\hat{\mathbf u}}{\lVert\boldsymbol\rho\rVert},-1,1\right)\right),\qquad
m_\mathrm{occ}=\frac{d_\mathrm{seg}-R_\mathrm{b}}{d_\mathrm{b}}
\tag{1}
```

探索の水準は地球周回では $e$、天体が遮りうるときは $\min(e,\,e_\mathrm{min}+m_\mathrm{occ})$ です。水準が $e_\mathrm{min}$ 以上の間、衛星は見えています。軌道は窓にわたって 1 回だけ伝播し、刻み $\Delta t$ でサンプルします。サンプルの間は慣性系の位置を 3 次 Hermite 補間で求め（$s=(t-t_0)/h$、$h$ は 2 つの状態 $(\mathbf r_0,\mathbf v_0)$, $(\mathbf r_1,\mathbf v_1)$ の間隔）、地球固定系へ回転します。

```math
\mathbf r(t)=(2s^3-3s^2+1)\mathbf r_0+h(s^3-2s^2+s)\mathbf v_0+(-2s^3+3s^2)\mathbf r_1+h(s^3-s^2)\mathbf v_1
\tag{2}
```

水準がマスクの下から上へ変わる所でパスが始まり（AOS）、上から下へ変わる所で終わります（LOS）。各交差は二分法で詰め、窓の端で開いたままのパスはそこで切ります。2 つのサンプルの間に収まる短いパスは、マスクより下の水準の局所最大から見つけ、パスごとの最大仰角は黄金分割探索で求めます。パスは AOS の順に並べます。全局を合わせた結果では重なる区間を先に結合し、同時の交信を二重に数えないようにします。パスは AOS の日に数え、最大の空白には最初の交信より前と最後の交信より後の空白も含めます。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `passes` | epoch, rad, s | パスごとに、局、AOS、LOS、最大仰角の時刻、最大仰角、継続時間 |
| `stations`, `combined` | 回数, s, rad | 局ごと、および全局合計のパス数、交信時間の合計、1 日あたりの交信時間、平均と最長のパス、最大の空白、最大仰角 |
| `days` | 回数, s | 日ごとのパス数と交信時間 |

### 検査と判定

可視は幾何を報告するもので、合否の判定はありません。入力の不足と計算エラーは実行の状態に引き続き出ます。

### 計算例

デモは高度 550 km の太陽同期軌道を 30 s 刻みで 86400 s 伝播します。`TOKYO_GS` は北緯 35.7126°、東経 139.762°、高度 40 m で、マスクは 10° です。解析はパスを 3 つ見つけます。値はプログラムの表示どおりに丸めています。

| 量 | 式 | 値 |
|---|---|---|
| パス 1: AOS 00:36:08.548、LOS 00:41:21.932（UTC） | (1) | 313.38409 s、最大仰角 16.84° |
| パス 2: AOS 02:10:06.460、LOS 02:16:58.695（UTC） | (1) | 412.23450 s、最大仰角 28.57° |
| パス 3: AOS 12:51:44.575、LOS 12:59:41.233（UTC） | (1) | 476.65833 s、最大仰角 80.29° |
| 交信時間の合計 | パスの和 | $313.38409+412.23450+476.65833=1202.27692$ s（1 日 20.04 分） |
| 最大の空白（パス 3 の終わりから窓の終わり） | | $86400-46781.233=39618.77$ s |
| 最初の空白、パス 2 と 3 の間 | | 2168.5 s、38085.9 s |

### 限界

- 屈折、地形、マスク以外の水平線の遮蔽はモデル化していません。
- 月周回では、パスは月がマスクより上にある窓（地球の自転による 1 日 1 回の窓）を、局から見て衛星が月の裏にある空白で切ったものです。軌道面が地球の方向を含む極軌道では、1 周のうち隠れる部分は $2\arcsin(R_\mathrm{M}/r)/2\pi$ で、高度 100 km では 39.4 % です。局が地球の中心から離れていること、地球の自転、月の動きで、各境は数度ずれます。
- サンプルの水準がすべてマスクより下で、局所最大もない短いパスは、見落とすことがあります。探索の許容は補間した軌道に対するもので、伝播の誤差は含みません。
- 窓は 1 日です。軌道が繰り返さない限り、パスも繰り返しません。1 日が地上軌跡の繰り返し周期を代表するとは限りません。

### 検証とソース

`ground/tests.rs` の `equatorial_passes_match_closed_form` は赤道のパスを閉じた式と比べ、`lunar_orbiter_passes_follow_the_moon_and_are_cut_behind_it` と `lunar_orbiter_is_never_seen_while_the_moon_is_below_the_horizon` は月周回を月の仰角と隠れる割合に対して確かめ（見える割合 60.5 %、手計算 60.6 %）、`station_range_is_the_distance_from_the_station_while_visible` は距離の範囲を別の手順の数え上げと比べ、`visibility.rs` の `gaps_include_edges` と `combined_does_not_double_count` は空白の規則と結合を手計算で確かめます。実装は[可視](../../../crates/lib/analysis/src/comm/visibility.rs)、[パスの集計](../../../crates/lib/analysis/src/comm/passes.rs)、[地上の幾何と探索](../../../crates/lib/astro/src/ground.rs)です。

## comm.data_throughput ダウンリンクの送信可能量と未送信データ

### 何に答えるか

選んだダウンリンクは、衛星が 1 日に生成するデータを運べるか。未送信のデータはどれだけ残るか。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| ダウンリンクの設定、レート | 成立する仰角（回線設計） | 送信可能量 $V_\mathrm{cap/day}$ | `link_closes` |
| パス、マスク | 時間の割り当て | 未送信量 $B$ | `capacity` |
| 1 日の生成量 | 送信可能量と未送信量 (1) | ダウンリンクの余裕 | `storage` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| ダウンリンクのレート、無線設定 | $R$ | bit/s | `analysis.comm.data_downlink` が link を指名する。選んだ回線の `data_rate`（省略時は送受信機の `data_rate_down`）と、[回線設計](#commlink_budget-回線設計)の無線設定 | 名前順で最初の下り |
| 要求リンク余裕 | $M_\mathrm{req}$ | dB | 下りの帯域を持つ局の `margin` 基準のうち最も厳しいもの（基準のない局は既定値として数えるので、ある局の緩い基準がほかの局の要求を緩めることはありません） | 3 |
| 探索窓 | $T,\Delta t$ | s | 可視と同じ | 可視と同じ |
| 月周回の成立判定の距離を評価する期間 | — | s | 回線設計と同じミッション期間、または 1 回限りの軌道の期間 | 回線設計と同じ |
| 1 日の生成量 | $G$ | bit/day | `cdh.data_budget` の `total_per_day`。その量の警告（レートの無い状態を 0 として除外したなど。ストレージ余裕の警告は含めません）は捨てず、判定に出します（この経路で運べるのは警告だけで、入力に違反の判定があれば拒みます） | 計算できること |
| パスの使用可能な割合、初期の未送信量 | $u,B_0$ | 1, bit | `analysis.comm.usable_pass_fraction`、`analysis.comm.initial_backlog` | 1、0 |
| ストレージ容量 | $C$ | bit | `verify.budget = "data"` を持つ最も厳しい `at_most` 要求 | 任意 |

### 式

送信可能量に数えるのは 1 本のダウンリンクだけで（ほかの下りは通知に名前だけ出します）、下りの帯域の設定を持たない局は数えません。データは一定の速度 $g=G/D$ で生成されます。交信中、送信機は有効レート $Ru$ で送り、待っているデータと、その時点で生成されるデータの両方を送れます。交信のない間は、待ちデータが $g$ で増えます。送信機は同時に 1 台しか働かないので、2 局が同時に見えるときは、先に始まったパスが区間を取り、後のパスは前のパスが終わった後の時間だけを得ます。

待ちデータを模擬する前に、各局を要求余裕で下りが成立する仰角より上に絞ります。これはフルレート $R$ での[回線設計](#commlink_budget-回線設計)の式 (2) から (7) と、その節の式 (1) の斜距離から求めます。地球周回では成立する仰角を水平線と天頂の間の二分法で求め、天頂で成立しない回線は成立しません。月周回では、選んだ下り回線を回線設計と同じ、局から見える間の最大距離で評価します。距離を評価する期間中に局から一度も見えないときは、回線設計と同じ地心距離に切り替えます。ほかの軌道で距離を時系列で求める場合は、パスの探索期間中の最大の地心距離を使います。時系列の距離で余裕が足りる局は、見えるパスをすべて数えます。成立しない局は除き、残った局のマスクを自分のマスクと成立する仰角の大きいほうへ引き上げます。パスは可視と同じく求めて AOS の順に並べ、各パスに直前に割り当てたパスが終わった後の時間を割り当てます（完全に重なったパスには割り当てません）。型付き入力で RF 設定を直接渡す場合、登録済みの局を重複なく指定します。成立を確認できた局がなく、対象局に未評価の局がある場合、全体は `not_evaluated` になり、その局の幾何学的なパスは数えます。

$D=86400$ s は 1 日です。$t_i$ はパス $i$ に割り当てた時間（s）、$B$ は未送信量（bit）です。継続時間 $\delta t$（s）の区間で、レートは交信中が $r=Ru$、それ以外が $r=0$ です。$V_\mathrm{sent}$ はその区間で送ったデータ（bit）です。区間は日の境界で分けます。

```math
V_\mathrm{cap/day}=\frac{Ru\sum_i t_i}{T/D},\qquad
V_\mathrm{sent}=\min(r\,\delta t,\;B+g\,\delta t),\qquad
B_\mathrm{next}=B+g\,\delta t-V_\mathrm{sent}
\tag{1}
```

`downlink_margin` として表示する 1 日の余裕は、比 $V_\mathrm{cap/day}/G-1$ です。`capacity` 判定の余裕とは別の量です。パスの中で待ちデータが空になる所に頂点を記録し、最大の未送信量は記録した頂点での最大です。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `link_closure`, `station_closures` | rad | 全体と局ごとの成立状況。`closes_above`（仰角つき）、`never_closes`、`not_evaluated`、`no_band_settings` |
| `station_closures[].slant_range`、`station_closures[].margin_db` | m, dB | 月周回の局ごとの成立判定の距離と回線余裕（$E_b/N_0$ から所要 $E_b/N_0$ を引いた値） |
| `passes`, `days` | s, bit | パスごとに、割り当て時間と送信可能量。日ごとに、生成量、送信可能量、送信量、日末の未送信量 |
| `capacity_per_day`, `generated_per_day` | bit/day | 公称の供給と需要 |
| `downlink_margin` | 1 | $V_\mathrm{cap/day}/G-1$ |
| `max_backlog`, `final_backlog`, `series` | bit | 最大と最終の未送信量、各頂点での未送信量 |

### 検査と判定

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `pointing:<link>@<station>` | — | — | `comm.link_budget` の (8a) と同じ |
| `link_closes` | — | 評価したすべての局で成立せず、未評価の対象局もない | 成立しない局がある（キーに局の名前が入り、その局は数えない） |
| `capacity` | 送信可能量 − 生成量（bit、予備なし） | 負 | — |
| `storage`（ストレージ容量があるときだけ） | 容量 − 最大の未送信量 | 負 | — |

通知 `downlinks_not_counted`（ok）が数えなかったダウンリンクを挙げます。

### 計算例

名前順で最初の下りは `s_down`（2 Mbit/s）で、`uhf_down` は数えません。要求余裕は 3 dB です。成立する仰角は 0.0252701 rad（1.448°）で、局のマスク 10° より低いので、パスは可視の計算例と同じです。

| 量 | 式 | 値 |
|---|---|---|
| 1.448° での $d$, $L_\mathrm{fs}$ | 回線設計 (1), (3) | 2548900 m, 167.5992 dB |
| 1.448° での余裕 | 回線設計 (7) | $78.5567-(167.5992-164.6528)-63.0103-9.6=3.000$ dB |
| 送信可能量 | (1) | $2000000\times1202.2769165=2404553833$ bit/day（約 301 MB） |
| 生成量 $G$ | `cdh.data_budget` | 22132224000 bit/day |
| 最終と最大の未送信量 | (1) | $22132224000-2404553833=19727670167$ bit |
| `capacity` の余裕 | — | −19727670167 bit（違反） |
| `downlink_margin` | — | $2404553833/22132224000-1=-0.8914$ |
| `storage` の余裕（`R_STORAGE`、8 GB） | — | $64000000000-19727670167=44272329833$ bit（適合） |

交信中のレート（2 Mbit/s）は生成レート（256160 bit/s）より高いのですが、3 つのパスのどれでも待ちデータは空にならないので、送信可能量はすべて使われます。待ちデータは 1 日の終わりに最大になるので、最終の未送信量は `max_backlog` でもあります。

### 限界

- 送信量には選んだダウンリンクを使います。次の段階では、データの種類をダウンリンクに割り当てて複数の回線を評価します。
- 生成は一様で、下りのレートは一定です。レート適応と局の運用計画はモデル化していません。
- 成立の判定は局ごとに 1 つの仰角のしきい値で行います。
- 模擬した待ちデータはストレージ容量で制限しません。要求に上限があるとき、`storage` 判定はその上限と模擬した最大未送信量を比べます。`cdh.data_budget` は、1 日の平均生成量から指定期間の保持量を見積もります。

### 検証とソース

`comm_link_rate.rs` は指定した回線のレートから求めた送信量を手計算と比べます。`central_bodies.rs` の `lunar_throughput_uses_the_link_budget_range_and_margin` は、月周回で局から見える場合と地心距離に切り替わる場合の両方で、成立判定の距離と余裕が回線設計と一致することを確かめます。`data_throughput/tests.rs` の `backlog_hand_calculation` と `capacity_is_rate_times_assigned_time` は待ちデータと送信可能量を手計算と比べ、成立する仰角そのものは `comm/link.rs` の `min_elevation_uses_the_central_body_radius` が確かめます。実装は[送信量](../../../crates/lib/analysis/src/comm/data_throughput.rs)、[成立](../../../crates/lib/analysis/src/comm/data_throughput/closure.rs)、[待ちデータの推移](../../../crates/lib/analysis/src/comm/data_throughput/backlog.rs)です。

## cdh.data_budget データ量とストレージ

### 何に答えるか

衛星は 1 日にどれだけのハウスキーピング（HK）データとミッションデータを生成するか。地上へ降ろせるまでデータを保持するのに、どれだけのストレージが要るか。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 部品のレート、モードの割合 | 部品の平均レート (1) | 1 日のデータ $G_\mathrm{HK}$, $G_\mathrm{mission}$ | `mode_shares` |
| HK のオーバーヘッド、圧縮 | 1 日の量 (2) | 必要容量 $B_\mathrm{req}$ | `storage_margin` |
| ストレージ、保持期間 | 容量と余裕 (3), (4) | ストレージの余裕 $m_\mathrm{store}$ | `downlink` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 1 台あたりのデータレート | $r_{i,s}$ | bit/s | 部品の属性 `hk_rate`, `mission_rate`（状態ごと） | 少なくとも 1 つの部品にレートが必要 |
| モードの割り当て | — | — | `modes/<ID>.toml`: 部品の状態、デューティ、稼働台数、予備の状態 | レートを持つのに割り当てが無い部品は、そのモードでは 0 として数え、警告する |
| モードの割合 | $w_m$ | 1（% で表示） | `analysis.power.mode_share.<mode>`。モードを持つケースでは、そのモードが割合 1 | 必須 |
| HK のオーバーヘッド | $o$ | 1 | `analysis.cdh.packet_overhead` | 0 |
| ミッションデータの圧縮 | $q$ | 1 | `analysis.cdh.compression_ratio`（圧縮後 / 圧縮前） | 1 |
| ストレージ、予備 | $C,s$ | bit, 1 | `obc` の役割を持つ部品の `storage_capacity` に `count` を掛けたもの。`analysis.cdh.storage_margin` | 容量は必須、予備は 0.20 |
| 保持期間 | $T_\mathrm{ret}$ | s | `analysis.cdh.retention` | 1 日 |
| 下りの量 | $V_\mathrm{down}$ | bit/day | 型つき入力 `downlink_per_day` | 設計の射影は設定しない |

### 式

各部品には状態ごとのデータレートがあります。[モード負荷](power.md#powermode_load-モード別消費電力)と同じく、モードの定義が状態、デューティ、台数を決め、モード内での部品の平均レート $\bar r_{im}$ が得られます。各モードの時間の割合で重み付けすると、1 日の平均になります。書かれているデータレートが値でも状態ごとの値でもない（ベクトルなど）ときと、単位が読めないときは、空の表にせず、部品を名指しした入力不足です。C&DH のモード表示では、その部品を 0 にせず値なし（合計なし・警告）にします。`storage_capacity` が書かれているのに読めないときも、その部品を容量の合計から外さず、部品を名指しした入力不足にし、`cdh.data_budget` は結果を出しません。データバジェットの表示（`fune budget data`）と `comm.data_throughput` は容量を使わないので、このときも値を出します。どのモードにも割り当てない時間はデータを生成しないものとし、警告で知らせます。圧縮率はミッションデータの流れに掛け、パケットのオーバーヘッドは HK に加える割合です。必要なストレージは、衛星が下りを送れない間、保持期間 $T_\mathrm{ret}$ にわたって生成されるデータです。データバジェットの表示（`fune budget data`、[バジェット](budgets.md)を参照）は同じ保持量を使い、要求の上限からシステム余裕を引いた量と比べます。ストレージの判定には、日ごとの発生量と保持量がいずれも有限で非負であることが必要です。

部品 $i$ とモード $m$ について、状態 $s'$ は時間の割合 $f_{ims'}$（デューティ）、台数 $n_{ims'}$、レート $r_{ims'}$ を持ちます（レートは bit/s）。$\bar r_{im}$ はモード $m$ での部品 $i$ の重み付きレート（bit/s）です。$G_\mathrm{HK}$ と $G_\mathrm{mission}$ は 1 日の量（bit）、$B_\mathrm{req}$ は必要容量（bit）です。$m_\mathrm{store}$ はストレージの余裕、$m_\mathrm{warn}$ はその警告の境目です。$D=86400$ s です。

```math
\begin{align}
\bar r_{im}&=\sum_{s'}f_{ims'}\,n_{ims'}\,r_{ims'} &&\tag{1}\\
G_\mathrm{HK}&=D\,(1+o)\sum_{m,i}w_m\,\bar r_{im,\mathrm{HK}},\qquad
G_\mathrm{mission}=D\,q\sum_{m,i}w_m\,\bar r_{im,\mathrm{mission}} &&\tag{2}\\
B_\mathrm{req}&=(G_\mathrm{HK}+G_\mathrm{mission})\,T_\mathrm{ret}/D &&\tag{3}\\
m_\mathrm{store}&=C/B_\mathrm{req}-1,\qquad m_\mathrm{warn}=\frac{s}{1-s} &&\tag{4}
\end{align}
```

$m_\mathrm{warn}$ は $B_\mathrm{req}\le(1-s)C$ を求めると得られます。ストレージが割合 $s$ を空けておくということです。$s=0.2$ なら $m_\mathrm{warn}=0.25$ です。状態や値が決まらない部品は式 (1) から除外し、警告を返します。$V_\mathrm{down}$ が与えられていれば、収支 $V_\mathrm{down}-(G_\mathrm{HK}+G_\mathrm{mission})$ も求めます。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `hk_per_day`, `mission_per_day`, `total_per_day`, `average_rate` | bit/day, bit/s | 1 日の生成量とその平均レート |
| `modes`, `parts` | bit/s, bit/day | モードごとの HK とミッションのレート（係数を掛けた後）、部品ごとの 1 日の量と割合 |
| `storage_capacity`, `storage_required`, `capacity_margin` | bit, bit, 1 | $C$, $B_\mathrm{req}$, $m_\mathrm{store}$ |
| `storage_reserve`, `required_capacity_margin` | 1 | $s$ と $m_\mathrm{warn}$ |
| `downlink_balance_per_day` | bit/day | $V_\mathrm{down}$ が与えられたときの下りの余剰 |

### 検査と判定

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `mode_shares` | — | 割合の合計が 1 より $10^{-9}$ を超えて大きい（入力エラー） | 割合の合計が 1 より $10^{-9}$ を超えて小さい |
| `hk:<kind>:<mode>`, `mission:<kind>:<mode>` | — | — | 状態や割り当ての問題（`<kind>` は `unassigned` か `missing_value`） |
| `storage_margin` | $m_\mathrm{store}$ | 0 未満 | 0 以上 $m_\mathrm{warn}$ 未満 |
| `downlink`（$V_\mathrm{down}$ があるときだけ） | $V_\mathrm{down}$ − 1 日の生成量（bit） | 負 | — |

$B_\mathrm{req}$ が 0 なら比を取れず、`storage_margin` は ok です。`storage_margin` を出すのはこの解析だけなので（`comm.data_throughput` は出しません）、要求で確かめるときは `verify.analysis = "cdh.data_budget"` と書きます。

### 計算例

デモでは、各モードで電源が入っている部品の HK レートの合計は $2000+500+1000+3\times200+1000+500=5600$ bit/s です（OBC、GPS、PCDU、リアクションホイール 3 台、スタートラッカー、UHF 送受信機）。パケットのオーバーヘッドは 0.1 です。カメラは動作中に 20 Mbit/s を出し、`MISSION` では時間の半分だけ動作し、圧縮率は 0.5 です。モードの割合は 0.1（`DOWNLINK`）、0.05（`MISSION`）、0.85（`NOMINAL`）です。OBC は 8 GB = 64000000000 bit を持ち、保持期間は 2 日です。

| 量 | 式 | 値 |
|---|---|---|
| 各モードの HK レート | (1), (2) | $5600\times1.1=6160$ bit/s |
| `MISSION` のミッションのレート | (1), (2) | $20\times10^6\times0.5\times0.5=5\times10^6$ bit/s |
| $G_\mathrm{HK}$ | (2) | $86400\times6160=532224000$ bit |
| $G_\mathrm{mission}$ | (2) | $86400\times0.05\times5\times10^6=21600000000$ bit |
| 1 日の合計 | (2) | 22132224000 bit（2.77 GB） |
| $B_\mathrm{req}$ | (3) | 44264448000 bit |
| $m_\mathrm{store}$ | (4) | $64000000000/44264448000-1=0.44586$（適合） |

### 限界

- 平均レートによる保持のモデルなので、交信がいつ起きるかは考慮しません。交信の窓を使うのは[送信量の解析](#commdata_throughput-ダウンリンクの送信可能量と未送信データ)です。
- 各モードのデータ量は固定レートから求めるので、待ち行列、ファイルシステムのオーバーヘッド、ストレージの冗長は含みません。

### 検証とソース

`cdh/data_budget/tests.rs` の `hand_calculated_budget`、`compression_and_overhead`、`storage_verdict_follows_the_reserve` は、集計、流れごとの係数、判定の境目を手計算と比べて確かめます。実装は[CDH の計算](../../../crates/lib/analysis/src/cdh/data_budget.rs)、[モードごとのレート](../../../crates/lib/analysis/src/cdh/data_budget/mode_rates.rs)、[射影](../../../crates/app/projection/src/cdh.rs)です。

## 参考文献

- Harald T. Friis, *A Note on a Simple Transmission Formula*, Proceedings of the IRE 34(5), 1946.
- James R. Wertz and Wiley J. Larson (eds.), *Space Mission Analysis and Design*, 3rd edition, Microcosm Press and Kluwer, 1999.
- David A. Vallado, *Fundamentals of Astrodynamics and Applications*, 4th edition, 2013.
- [設計モデル](../../model.md#54a-communication-settings-analysiscommtoml)。
