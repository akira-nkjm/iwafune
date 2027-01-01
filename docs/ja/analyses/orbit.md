# 軌道解析

宇宙機が太陽と地球に対してどこにいるか、ミッション中に蝕に入る時間がどれだけあるか、大気抵抗のもとで軌道がどれだけ持つかを求める解析です。
電源、熱、姿勢系、通信、放射線のページが前提にする軌道、時刻、影の規約もここで定めます（[共通の前提](#共通の前提)を参照してください）。

| ID | 目的 | 主な入力 | 主な出力 |
|---|---|---|---|
| `orbit.geometry` | ミッション中の幾何条件の極値を求めます | フェーズの軌道と期間 | 太陽・地球距離、角度、光の伝播時間 |
| `orbit.eclipse_season` | 最長の蝕と β 角の範囲を求めます | 軌道要素、ミッション期間 | 本影・半影時間、β 角の極値 |
| `orbit.decay` | 高度低下と軌道維持を見積もります | 地球周回軌道、抗力面積、質量 | 軌道寿命、高度履歴、年間 ΔV |

## 共通の前提

### 時刻と元期

`Epoch` は J2000.0（2000-01-01T12:00:00）からの経過秒を浮動小数点数で保持します。文字列は ISO 8601 で読みます（`YYYY-MM-DD` に `Thh:mm:ss[.fff]` と `Z` を続けて書けます。日付だけなら 00:00 とみなします）。
モデルは協定世界時（UTC）、地球時（TT）、太陽系重心力学時（TDB）を区別せず、うるう秒も無視します。グリニッジ平均恒星時（GMST）は IAU 1982 の多項式で求め、UT1 は UTC とみなします。

### 座標系

- 地球中心慣性座標系（ECI）の軸は J2000 の平均赤道と平均春分点です。ほかの天体を回る軌道を含め、軌道状態はすべてこの軸で表し、他の天体では原点だけをその天体の中心に移します。
- 地球中心地球固定座標系（ECEF）は、ECI の $z$ 軸まわりに GMST だけ回転した座標系で、歳差、章動、極運動は含めません。測地座標は WGS84 です。機体座標系は姿勢に従います（[姿勢系のページ](aocs.md)）。

### 軌道の定義

![傾斜した楕円軌道の要素](../../assets/figures/orbit-elements.svg)

*$\Omega$ は基準方向から昇交点まで、$\omega$ は軌道面内で昇交点から近点まで測ります。*

| 記号 | 意味 | 単位 |
|---|---|---|
| $a,p,R$ | 軌道長半径、半通径、天体基準半径 | m |
| $e,J_2$ | 離心率、重力場の二次帯状係数 | 1 |
| $i,\Omega,\omega,M,E$ | 軌道傾斜角、昇交点赤経（RAAN）、近点引数、平均近点角、離心近点角 | rad |
| $\mu,n$ | 重力定数、平均運動 | m³/s², rad/s |

軌道は `conditions/orbit.toml` から読みます。フェーズに `[orbit]` テーブルがあれば、設計の軌道をそのテーブルが丸ごと置き換えます。キー `source` は `elements`（既定）、`state`、`libration`、`transfer`、`table` から選びます。

- `elements` は `central`（既定は地球）まわりの元期 `epoch` の平均要素です。`semi_major_axis` または `altitude`、`inclination` または `sun_synchronous = true` を書き、`eccentricity`、`raan`、`arg_perigee`、`mean_anomaly` を書かなければ 0 です。`inclination` と `raan` を明示すれば導出した値よりそちらを優先します。
- 太陽同期では、地球に限り、式 (1) の $J_2$ による昇交点の移動率 $\dot\Omega$ が $n_\odot=2\pi/(365.2422\ \mathrm{d})$ に等しくなる傾斜角を選びます。つまり $\cos i=-n_\odot/\bigl(\tfrac32\,nJ_2(R/p)^2\bigr)$ です（$|\cos i|>1$ なら解なし）。ほかの天体では `inclination` を書いてください。
- 地球周回の要素軌道では、`raan` を省略すると、`ltdn`（`"HH:MM"`）で指定した元期の降交点の真太陽時から RAAN が決まります。ほかの天体の要素軌道では `ltdn` を使わず、明示した RAAN を使います。省略時は既定値の 0° です。
- `state` は元期 `epoch` の `position` と `velocity`（中心天体基準、ECI 軸）と、一回限りの `span` です。要素も高度も持ちません。
  状態軌道に補間の表が要るとき、格子が 100 万サンプルを超えるなら、実行はエラーを返します。状態から要素への換算は、角運動量が 0 でなく、離心率が 1 未満であることを求めます。
- `libration` は円制限三体問題の周期軌道（`primary`、`secondary`、`point`、ハローでは `amplitude_z` と `branch`）を天体暦の上に載せたもので、力モデルによる伝播ではありません。
  ハローの補正は、周期が Richardson の見積もりから 25 % より離れたものを退けます。ケースの元期を変えても、ハローの位相を測る元の面は保たれます。
- `transfer` は、日付つきの `[transfer]` を持つ `maneuver` の巡航弧です（[`propulsion.maneuvers`](propulsion.md) と[設計モデル](../../model.md)を参照）。
- `table` は、ほかの道具で設計した `tables/<table>` の行（時刻、位置、速度）です。一回限りで、行の間は 3 次エルミート補間とし、伝播はしません。行の範囲の外の時刻はエラーです。書式と補間の誤差は[設計モデル](../../model.md) §7.13 にあります。

`orbit.eclipse_season` と `orbit.decay` は要素が必要で、それ以外の出どころでは `source` を不足入力として報告します。食の季節から太陽電池とバッテリーの大きさを決める `power.sizing` も同じです。軌道に沿った食そのものは、どの出どころでも `power.orbit_generation` が求めます。`orbit.decay` は地球周回軌道だけが対象でもあり、ほかの天体を回る軌道では実行せず、不足入力 `central` に「Not applicable: the decay model covers orbits around the Earth only」という理由をつけて返します。

### 伝播器

キー `propagator` は `kepler`、`j2`（既定）、`numerical` を選びます。
`kepler` は平均近点角を $M=M_0+nt$ で進めます。`j2` は $a$、$e$、$i$ を固定し、$\Omega$、$\omega$、$M$ だけを永年変化率で動かします（Vallado の式 9-41。短周期項なし）。

```math
\begin{aligned}
n&=\sqrt{\mu/a^3},\quad p=a(1-e^2),\quad k=nJ_2(R/p)^2\\
\dot\Omega&=-\tfrac32 k\cos i,\qquad
\dot\omega=\tfrac34 k(5\cos^2i-1)\\
\dot M&=n+\tfrac34 k\sqrt{1-e^2}(3\cos^2i-1)
\end{aligned}\tag{1}
```

サンプル化に使う周期は平均近点角の変化を含めた周期ではなく、ケプラー周期 $2\pi/n$ です（高度 550 km では差は 0.1 % 未満）。
`numerical` は DOP853 を使う Cowell 法で、点質量、$J_2$、第三体の加速度を足します（[力モデル](../../../crates/lib/astro/src/force.rs)を参照）。力モデルには EGM96、太陽輻射圧、大気抵抗、潮汐、相対論、推力も入れられますが、解析からは選べません。状態ベクトルの軌道は、中心天体の点質量と $J_2$、第三体として太陽と月（または地球）を既定で使います（太陽まわりでは太陽、惑星、地球の点質量）。

解析が使うのは数値伝播の一部です。

- 軌道要素で書いた軌道は、`propagator = "numerical"` と書かない限り、解析的に（`kepler` か `j2`。省略すると `j2`）伝播します。`numerical` と書くと、**時系列の解析**（電源、熱、地上局の可視と伝送量、姿勢系の時系列、1 日の捕捉粒子環境）は、数値積分した軌道をサンプルします。書かれた要素は $J_2$ の**平均要素**として読み、元期で接触状態に換算してから（1 次の短周期項。`sat_astro::orbit::short_period`）、要素軌道の力で積分します。力は $J_2$ 重力、第三体の太陽と月、設計の衛星の値から求める大気抵抗と太陽輻射圧です（[要素軌道の力](#要素軌道の数値伝播の力)）。解析が力モデルを自分で足すことはありません。軌道は解析の実行ごとに 1 回だけ表に積分する（格子の刻みは周期の 1/100 以下、格子の間は 3 次エルミート補間）ので、数値でも実行時間は解析的な軌道とほぼ同じです。
- **解析的なままのもの。** 書かれた要素から読むものは、平均要素と解析モデルのままです。β 角、サンプルに使う周期、高度と長半径、`orbit.eclipse_season`、`orbit.decay`、`orbit.sun_distance`、`orbit.geometry`、推進系のマヌーバと軌道履歴の連鎖が当たります。長い期間を要素から伝播する解析は、結果の判定 `orbit_propagation` でそのことを伝えます（「この解析は軌道を要素から読み、書かれた平均要素を J2 の永年項で解析的に伝播します…」）。ケースの `beta` は、換算の前に平均要素の RAAN を決めます。
- **黙って切り替えません。** 数値の軌道をサンプルした解析の結果には、プロパゲータ、使った力、値が足りず外した力とその理由を示す判定 `orbit_propagation`（`ok`）が付きます。平均 → 接触の換算が受けない軌道（赤道面に近い、臨界傾斜角に近い、離心率が 0.5 以上）は `j2` に戻り、`fune check` が理由つきで警告し（`setting.not_applied`）、解析の結果にも同じ理由の `warning` が付きます。要求したせいで失敗する解析はありません。フェーズの `[orbit]` も同じ扱いです。
- $J_2$ の平均軌道と数値の軌道は短周期項（$J_2 (R/a)^2 a$ 程度。高度 550 km で 6.3 km）だけ異なり、主に動径方向です（周回平均の半径は平均長半径より数 km 大きくなります）。蝕の入りと出は数秒動き、影の縁を浅い角度で横切る高い β ほど大きく動きます。
- 状態ベクトルで書いた軌道、`method = "propagated"` のマヌーバ、`propulsion.transfer_check` は、中心天体まわりの既定の力だけ（大気抵抗も太陽輻射圧もなし）で数値伝播を使います。`Propagator::Numerical` は要素を接触要素として読むので、同じ数値でも別の軌道になります（`propagator = "numerical"` の要素軌道は、上のとおり要素を平均要素として読みます）。

#### 要素軌道の数値伝播の力

| 力 | 必要な値 | 値が足りないとき |
|---|---|---|
| 中心天体の重力（$J_2$）と第三体（地球まわりでは太陽と月） | なし | 常に入る |
| 大気抵抗（地球まわりの軌道だけ） | 質量、抗力の面積、$C_d$ | この力だけ外す |
| 太陽輻射圧 | 質量、面積、反射係数 $C_r$ | この力だけ外す |

伝播の報告は、実際の中心天体について第三体を挙げます。たとえば月まわりの軌道は、自動の地球の項を含み、月を第三体から除きます。$J_2$ の平均 → 接触の換算は、角度に長周期の $\sin(2\omega)$ の項を、離心率と傾斜角に $\cos(2\omega)$ の項を含みます。

値の出どころは `orbit.decay` と同じで、どの値にも 2 つめの決め方はありません。

- **質量**は部品の質量の合計（`structure.mass_properties` の合計）です。
- **抗力の面積**は、`conditions/orbit.toml` の `[decay]` の `drag_area` が書かれていればその値、なければ、関節の角度に置いた部品の箱の、全方向の平均の投影面積です（`orbit.decay` の規則。`area_source`）。
- **$C_d$** は `analysis/aocs.toml` の `drag_coefficient`、なければ 2.2（`orbit.decay` の既定）です。
- **$C_r$** は `analysis/aocs.toml` の `srp_coefficient`、なければ 1.3 です。$C_r$ は完全吸収の面で 1、完全な鏡面反射で 2 です（Montenbruck and Gill, *Satellite Orbits*, 3.4 節）。1.3 は箱形の衛星の慣例の値です。
- **太陽輻射圧の面積**は `analysis/aocs.toml` の `srp_area` が書かれていればその値、なければ抗力の面積です（設計にほかの代表面積はありません。どちらを使ったかは注意の文には出ないので、2 つが違うときは `srp_area` を書いてください）。

大気抵抗はキャノンボールモデルで、$\mathbf{a}=-\tfrac12\rho\,C_d\,(A/m)\,|\mathbf{v}_{rel}|\,\mathbf{v}_{rel}$、速度は共回転する大気に対する相対速度、大気は指数大気です（Vallado 第 4 版、表 8-4）。密度は高度だけで決まり、太陽活動には依りません（太陽活動の条件は `orbit.decay` が持ちます）。モデルの表は 1000 km までで、その上は最上層の式が続くので、高度の上限は足していません（そこでの密度は無視できます）。太陽輻射圧もキャノンボールモデルで、$a=P\,C_r\,(A/m)$、$P=S/c$ は太陽からの距離に合わせて変え、中心天体の円錐の影の中では 0 にします。大気のモデルがない天体のまわりでは抗力を、太陽まわりでは太陽輻射圧を入れません。

**黙って外しません。** 値が足りない力だけを外し、残りは加えます。判定 `orbit_propagation` は使った力と外した力を理由つきで示し（"atmospheric drag left out: no drag area"）、`fune check` も同じ内容を情報（`propagation.force_left_out`）として示します。設計は有効なので警告にはしません。

**限界。**

- 書かれた要素は、元期の平均要素のままです。ケースの `epoch` へは $J_2$ の永年項だけで進め、その間に抗力は働かないので、設計の元期から遠いケースの元期までに抗力で失う高度は持ち越しません。それを見るのは `orbit.decay` です。
- 長い期間の解析（`orbit.eclipse_season`、`orbit.decay` など）は解析的なままです。
- 平均 → 接触の換算には抗力を含めず、面積は一定です（姿勢への依存はありません）。

**計算例（6U のデモ、高度 550 km の太陽同期軌道。作業用の複製で `fune set conditions.orbit.propagator numerical` と設定）。** デモの質量は 5.55 kg、抗力の面積は 0.108 m²（面積質量比 0.0195 m²/kg）、$C_d$ は 2.2、$C_r$ は 1.3 で、3 つの力がすべて入ります。抗力による減速は $a_d=\tfrac12\rho C_d (A/m) v^2\approx 4\times10^{-7}$ m/s² です（550 km で $\rho=3.19\times10^{-13}$ kg/m³、$v=7.59$ km/s）。接線方向の一定の減速で衛星は軌道に沿って $\tfrac32 a_d t^2$ 進みます（エネルギーを失って周期が縮むため。直接の変位 $\tfrac12 a_d t^2$ の 3 倍です）。1 日で約 4 km、蝕の時刻にして 0.6 秒です。地球の扁平のため極の近くは軌道の高度が高く、周回平均はこの 0.8〜0.85 倍になります。解析への効きもそれだけ小さく、解析的な $J_2$ の軌道に対する数値の軌道の短周期項が蝕を数秒動かすのと対照的です。

| KPI | 解析的（`j2`） | 数値、重力と第三体 | 数値、抗力と太陽輻射圧を含む |
|---|---|---|---|
| `power.orbit_generation` の日照率 | 78.441 % | 78.593 % | 78.592 % |
| `power.energy_balance` の周回収支 | 12.995 W | 13.013 W | 13.012 W |
| `comm.visibility` の 1 日の接触時間 | 1202.3 s | 1212.4 s | 1212.4 s |

高度 550 km で 1 周から 1 日の期間なら、抗力と太陽輻射圧の効きは短周期項より小さくなります。along-track の効きは期間の 2 乗と面積質量比に比例して大きくなるので、低い軌道や数日の期間では `orbit.decay` と見比べて読んでください。

### 太陽・月・惑星の位置

天体の位置は `sat_astro::ephem` だけが返します（幾何位置、ECI 軸）。解析式はつねに使えます（DE440 に対する誤差は太陽方向で最大 0.0006°、月方向で最大 0.005°）。JPL の DE440 天体暦（データセット `de440`、1849 年から 2150 年）は、導入済みなら範囲内の時刻に使います。どちらを使ったかは `orbit.geometry` が区間ごとに `ephemeris` で報告します（DE440 になるのは、その区間が読むすべての（天体, 日時）の組を表が覆うときだけです。`sat_astro::ephem::source_for_reads` が、計算が読む組で決めます。太陽は区間の両端で、そのほかの天体は、それを読む軌道の期間の両端で読みます（連鎖では各弧の天体をその弧の期間と組にするので、後の弧だけが使う天体を前の弧で検査しません）。秤動点の軌道は位相の基準元期でも 2 天体を読み、副天体の速度は各読取りの前後およそ 60 秒の位置の差分から取るので（`sat_astro::ephem::CentralBody::state_about_parent_reads`。日付つきの遷移と同じ規則）、その日時も含めます。元期をフェーズの始めに付け替えると、基準元期は区間より前に残ります。読む天体は、太陽、中心天体、数値伝播が読む天体（力モデルの第三体。地球の既定のモデルでは月で、固体潮汐でも月です。秤動点の軌道では 2 天体、連鎖ではすべての弧）です。解析的な地球周回の軌道が読むのは太陽だけなので、太陽だけを覆う表でも `de440` になります）。

### 蝕のモデル

![β 角と円錐影](../../assets/figures/orbit-shadow.svg)

*β 角は軌道面から測ります。内側の境界は本影、外側の境界は半影の端です。*

蝕の判定は `sat_astro::shadow` だけが行います。中心天体は赤道半径の球とみなします（ほかの天体が影を作るのは秤動点の軌道だけで、地球・月系の点では地球も影を作ります）。
既定は円錐影モデルです。宇宙機から見て、太陽と掩蔽する天体は視半径 $\alpha$ と $\rho$ の円盤で、中心は $c$ だけ離れています。

```math
\alpha=\arcsin\frac{R_\odot}{d_\odot},\qquad
\rho=\arcsin\frac{R_b}{d_b},\qquad
c=\arccos\frac{\mathbf d_\odot\cdot\mathbf d_b}{d_\odot d_b}\tag{2}
```

$\mathbf d_\odot$ と $\mathbf d_b$ は宇宙機から太陽と天体の中心へ向かうベクトルです。日照率 $f$ は太陽円盤のうち隠されない部分の割合で、$A_\cap$ は 2 つの円盤が重なる面積です（Montenbruck と Gill の 3.4.2 節）。

```math
f=\begin{cases}
1, & c\ge\alpha+\rho\\
0, & c\le\rho-\alpha\\
1-\rho^2/\alpha^2, & c\le\alpha-\rho\\
1-A_\cap/(\pi\alpha^2), & \text{otherwise}
\end{cases}\tag{3}
```

場合分けは全日照、本影、環状蝕、半影（$0<f<1$）です。太陽まわりでは影はありません。
円柱影モデルは 2 値です。夜側（$\mathbf r\cdot\hat{\mathbf s}<0$）で太陽と天体を結ぶ軸から $R_b$ 以内なら $f=0$、それ以外は $f=1$ です。半径 $a$ の円軌道では蝕の半角 $\varphi=\arcsin(R/a)$ を与えます。

![円柱影モデルでの蝕の弧](../../assets/figures/orbit-eclipse-arc.svg)

*$\beta=0$ のときの軌道法線方向から見た図です。太陽と地球を結ぶ軸の両側にそれぞれ半角 $\varphi=\arcsin(R/a)$ の範囲で、軌道は影の中にいます。*

### β 角

符号つきの β 角は太陽方向と軌道面のなす角です。

```math
\beta=\arcsin(\hat{\mathbf h}\cdot\hat{\mathbf s})\tag{4}
```

$\hat{\mathbf s}$ は中心天体から太陽への単位ベクトル、$\hat{\mathbf h}$ は軌道面の単位法線です。太陽中心の軌道には β 角がありません。
ケースの `beta` の上書き（要素の軌道だけ）は、要求した $\beta$ が元期に成り立つよう RAAN を置き換えます。届かない β 角は入力エラーで、取れる範囲を示します。$\pm 90^\circ$ の外の β 角も入力エラーです。赤道軌道は置くべき交点がなく、β 角は太陽の赤緯で決まるので、その値だけを受け付け、RAAN は 0 のままにします。

### 軌道のサンプル化

時系列の解析は、格子を `OrbitSampling`（軌道、期間、刻み、任意の β 角）という 1 つの記述で共有します。既定値は `analysis::spec::sampling` にあり、格子 $0,\Delta t,2\Delta t,\dots$ の最後は必ず期間にちょうど合わせます。

タイムラインは基本格子に、中心天体と親の天体の影の境界付近のサンプルを足します。軌道状態だけを読む解析と地上局の探索は基本格子を使います。

| サンプル化 | 期間 | 刻み $\Delta t$ |
|---|---|---|
| 時系列（通常） | 周回数（既定は 3）に周期 $P$ を掛けた長さ。一回限りの軌道は全期間 | $\max(30\ \mathrm{s},P/200)$ |
| 軌道平均 | 1 周 | 同じ |
| 日次（地上局） | 86,400 s。一回限りの軌道がそれより短ければその期間 | $\min(600\ \mathrm{s},\max(30\ \mathrm{s},P/200))$ |

$P$ はケプラー周期です（一回限りの軌道ではその期間）。ケースはフェーズの選択、`beta` の指定、開始時刻 `epoch`（要素をその日付まで進めます）、`sun_distance` を指定でき、`orbit.eclipse_season` と `orbit.decay` はこれらの上書きを無視します。

### 最悪日

`fune case from-eclipse`、`fune case from-geometry`、`fune case from-sun-distance` は、これらの解析が見つけた日付（最長の蝕、距離の極値）をケースに変えます。

### デモ軌道の昇交点移動の計算例

デモの軌道（`fixtures/demo-6u`）は、高度 550 km の円軌道で、`sun_synchronous = true`、`ltdn = "10:30"`、元期は 2027-04-01 です。このとき $a=6928137$ m、$p=a$ です。

| 量 | 式 | 値 |
|---|---|---|
| $n$、$P$、$k$ | (1) | $1.09482\times10^{-3}$ rad/s、$5738.99$ s、$1.00456\times10^{-6}$ rad/s |
| $\cos i$、$i$ | 太陽同期の条件 | $-0.132134$、$i=97.5930^\circ$（プログラムが出力する $1.703318$ rad と同じ値） |
| $\dot\Omega$ | (1) | $+1.99106\times10^{-7}$ rad/s、1 日あたり $0.985647^\circ$。365.2422 d では $360.000^\circ$ で、昇交点は平均太陽に追従します |

### 共通の前提のソース

[元期](../../../crates/lib/astro/src/time.rs)、[永年変化率](../../../crates/lib/astro/src/orbit/analytic.rs)、[β 角](../../../crates/lib/astro/src/orbit/beta.rs)、[影](../../../crates/lib/astro/src/shadow.rs)、[既定の格子](../../../crates/lib/analysis/src/spec/sampling.rs)。

## orbit.geometry ミッション幾何

### 何に答えるか

ミッションの区間ごとに、地球と太陽までの距離の極値、太陽・地球・探査機の角（SEP）の最小値、片道の光の伝播時間の最大値です。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| フェーズの軌道、元期 | 地心位置 | 地球・太陽距離の極値 $d_\mathrm{Earth}$、$d_\mathrm{Sun}$ | — |
| 区間の期間 | 距離、角、光の伝播時間 (5) | SEP の最小値 $\theta_\mathrm{SEP}$ | |
| | 極値の探索 | 光の伝播時間の最大値 $\tau$ | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 軌道と元期 | $\mathbf r,t_0$ | m, date | フェーズの `[orbit]` または `conditions.orbit` | 必須 |
| 区間の期間 | $T$ | s | フェーズの `duration` | 周期軌道の 1 周 |

### 式

区間はフェーズごとにフェーズの順に 1 つずつで（フェーズがない設計では設計の軌道が 1 区間）、各区間はその軌道の元期から始まります。期間は、軌道が一回限りの期間を持てばそれ、なければフェーズの `duration`、それもなければ 1 周です（`span_basis` は `one_off`、`phase_duration`、`one_cycle`）。位置は地心 ECI 軸で表し、地球距離には大きな 2 つの位置の引き算を避けるため軌道半径をそのまま使います。

$\mathbf x$ と $\mathbf s$ を地心基準の宇宙機と太陽の位置（m）、$\angle$ を 2 つのベクトルのなす角（rad）、$c=299792458$ m/s とします。
SEP は地球での太陽と探査機のなす角で、SPE は探査機での太陽と地球のなす角です。太陽・地球・探査機の三角形では $\theta_\mathrm{SEP}+\theta_\mathrm{SPE}+\theta_\mathrm{S}=\pi$ が成り立ちます。$\theta_\mathrm{S}$ は太陽での角です。

```math
d_\mathrm{Earth}=\|\mathbf x\|,\quad d_\mathrm{Sun}=\|\mathbf s-\mathbf x\|,\quad
\theta_\mathrm{SEP}=\angle(\mathbf s,\mathbf x),\quad
\theta_\mathrm{SPE}=\angle(\mathbf s-\mathbf x,-\mathbf x),\quad \tau=d_\mathrm{Earth}/c\tag{5}
```

太陽を回る軌道では $d_\mathrm{Sun}$ に軌道半径を使います。

**極値。** 期間を $T/720$ の刻みでサンプル化し（`sample_step`）、各サンプルで式 (5) を評価します。各量の最小と最大のサンプルは、前後のサンプルの間で黄金分割探索により詰めます（巡航弧の連鎖では弧の境界も候補です）。区間が読むすべての（天体, 日時）の組が DE440 の範囲内のときだけ、暦は `de440` です。組は、各天体をそれを読む軌道の期間の始めと終わりで読み（秤動点の軌道では位相の基準元期と、速度の差分が読む日時も）ます。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `sun_distance`, `earth_distance` | m | 最小値と最大値（それぞれ日付つき） |
| `sep_min` | rad | 太陽・地球・探査機の角の最小値（日付つき） |
| `light_time_max` | s | 片道の光の伝播時間の最大値（日付つき） |
| `series` | m, rad | 区間の始めからの時間に対する太陽距離、地球距離、SEP、SPE |
| `span`, `span_basis`, `sample_step` | s | 区間の期間、その決め方、刻み |
| `phase`, `central`, `start`, `ephemeris` | | 区間の識別と使った暦 |

### 検査と判定

判定はありません。区間が空の場合と期間が正でない場合は入力エラーです。

### 計算例

デモの `LEOP` 区間は、フェーズの `duration` が 30 d = 2,592,000 s です。

| 量 | 式 | 値 |
|---|---|---|
| `sample_step` | $T/720$ | $2592000/720=3600$ s |
| $d_\mathrm{Earth}$ | (5) | 軌道上のどこでも軌道半径 $6378137+550000=6928137$ m に等しく、プログラムも最小値と最大値を同じ値で出します（差は 2 nm） |
| $\tau$ | (5) | $6928137/299792458=0.02310978$ s で、`light_time_max` に一致します |
| $d_\mathrm{Sun}$ | (5) | $1.4945019\times10^{11}$ m から $1.5070834\times10^{11}$ m の範囲で、$1\ \mathrm{AU}\,(1\pm0.0167)$ に軌道半径の ± を加えた範囲に収まります |
| `sep_min` | (5) | 2027-04-30T23:00:38Z に 0.310826 rad。円軌道では $\lvert\beta\rvert$ に当たります |
| `orbit.eclipse_season` の $\beta$ | (4) | その時刻に 0.312526 rad（2027-04-30T00:00Z）と 0.310754 rad（2027-05-01T00:00Z）の間を補間して 0.31082 rad。2 つの解析は一致します |

### 限界

- 探索は、極値のサンプルの前後の区間に極値が 1 つだけあると仮定します。サンプルの刻みより速い変動は分解できないので、長い区間の低軌道では地球・太陽間の角が粗くサンプル化されます。
- 地球周回軌道の SEP は 1 周ごとに一巡する地心方向の差なので、合の指標にはなりません。

### 検証とソース

`orbit/geometry/tests.rs` の `leo_one_cycle` が円軌道の地球半径、光の伝播時間、太陽距離の範囲を確認し、幾何そのものは `timeline/geometry/tests.rs` で試験します（角の和や余弦定理など）。
ソースは[解析](../../../crates/lib/analysis/src/orbit/geometry.rs)、[幾何の評価器](../../../crates/lib/astro/src/timeline/geometry.rs)、[極値の探索](../../../crates/lib/astro/src/timeline/geometry/extremes.rs)です。

## orbit.eclipse_season β 角と蝕の季節変化

### 何に答えるか

ミッション中に β 角と本影・半影の時間がどう変わるかと、最長の蝕になる日付です。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 要素の軌道 | β 角 (4) | β 角の極値 $\beta_\mathrm{min}$、$\beta_\mathrm{max}$ | — |
| ミッション期間 | 日照率 (3) | 最長の蝕 $T_\mathrm{eclipse}$ | |
| 季節刻み | 1 周の時間 (6) | 蝕なしの期間 | |
| | 円柱影の検算 (7) | 親の天体による蝕 | |
| | 親の天体の探索 | | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 要素の軌道 | — | — | 有効な `[orbit]` | 必須 |
| ミッション期間 | $T$ | s | `input = "mission_duration"` の `at_least` 要求 | 必須 |
| 季節刻み | $\Delta t$ | s | `conditions.orbit.eclipse_season.step` | 86,400 s |
| 軌道履歴 | — | — | 数値伝播するマヌーバ | 一定の軌道 |

### 式

各サンプル日では 1 周のあいだ太陽を空間に固定し、影は球とみなした中心天体について式 (3) で求めます。軌道そのものを使います（ケースの `beta` と `epoch` は無視します）。日付ごとの表が数えるのは中心天体の影だけで、中心天体の親の天体（月周回なら地球）の影は、下のとおり別に探します。地球周回には親の天体の影がなく（親は太陽で、太陽は影を作りません）、月が地球周回機に落とす影は数えません。

ミッションを 0 から $T$ まで $\Delta t$ ごとにサンプル化します。各日付では有効な軌道から式 (4) の $\beta$ を求めます。軌道上では、式 (3) の円盤の重なりを表す符号付きの余裕を走査し、極値と接触を詰めます。走査の刻みは通常 $\max(5\ \mathrm{s},P/1200)$ で、近点を速く通る軌道では短くします。接触は 1 µs の時刻幅まで二分法で求めます。

```math
T_\mathrm{eclipse}=\sum_i (t_{\mathrm{out},i}-t_{\mathrm{in},i})=T_\mathrm{umbra}+T_\mathrm{penumbra}\tag{6}
```

本影は太陽を完全に隠す区間で、半影は外側の接触の間から本影を除いた区間です（環状蝕も含みます）。最長の蝕と $\beta$ の極値は日付の中から選び、蝕なしの期間は季節格子上の台形積分で求めます。

半径 $a$ の円軌道で太陽を固定した場合、円柱影モデルには閉じた形があります（上の図、Montenbruck と Gill の 3.4.1 節）。

```math
T_\mathrm{cyl}=\frac{P}{\pi}\arccos\frac{\sqrt{a^2-R^2}}{a\cos\beta}\tag{7}
```

$|\beta|\ge\arcsin(R/a)$ では 0 です。高度 550 km の軌道では、円錐影の結果との差は 0 s から 30 s です。

**親の天体による蝕。** 月のような衛星を中心天体とする軌道（`Trajectory::extra_shadow_caster`）は、親の天体の影（たとえば月食）も通ります。この蝕は年に数回しかなく数時間続くので、1 日に 1 周だけ見る方法では見落とします。また周期的ではないので、日付ごとの表と、電源サイジングが繰り返す蝕として読む `longest`・`max_eclipse_duration` には入れません。次の 2 段階で探します。

1. 季節全体を 300 s ごとに、軌道を使わず幾何だけで走査します。中心天体の中心から見て、太陽と親の天体は角半径 $a$、$b$、距離 $d_\odot$、$d_\mathrm{p}$ の円盤で、離角は $c$ です。影が中心から遠地点半径 $r_\mathrm{max}$ 以内の点に届くのは、余裕 $g=c-(a+b)-r_\mathrm{max}(1/d_\mathrm{p}+1/d_\odot)$ が正でないときだけです。走査区間の両端の $g$ の小さいほうが、区間での $g$ の変化量以下なら候補にします（なめらかな $g$ が端の値より下がる量はこれを超えません）。隣り合う候補はつなぎ、中心天体自身の影の蝕がつながる場合も蝕が欠けないよう、前後を軌道 1 周ぶんずつ広げます。
2. 候補の期間で、太陽と親の天体の位置を時間とともに動かし、時系列と同じ探索で各天体の影の境界を求めます。一方または両方の影に入り続ける区間のうち、親の影を含むものを出します。期間の端で蝕が続いていれば、期間内の部分を報告します。マヌーバを伝播する場合は候補の期間の始めの軌道を使います。

費用は、全期間の幾何の走査、候補の期間での軌道の伝播、境界を詰める評価です。

**候補日。** 1 日ではなく季節の最悪を見る解析（`power.sizing`）は、見る日を `EclipseSeasonOutput::candidates` から取ります。候補日を選ぶのはここだけです。最長の蝕の日（先頭）、符号つきの β 角が最大・最小の日、$\lvert\beta\rvert$ が最小の日（$\lvert\beta\rvert$ の最大は符号つきの両端のどちらか）、月周回なら親の天体が関わる最長の蝕です。複数の説明に当たる日は、その種類をすべて並べた 1 つの候補になります。親の天体の候補は蝕の始めから始まり、β 角は最も近いサンプル日のものです。この一覧は出力から求める関数で、出力の欄ではありません。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `points` | date, rad, s | 各日付の β 角と 1 周あたりの本影・半影の時間 |
| `longest`, `max_eclipse_duration` | date, s | 本影と半影の和が最長のサンプル |
| `beta_min`, `beta_max` | rad | 符号つき β 角の最小値と最大値（日付つき） |
| `eclipse_free_samples`, `eclipse_free_duration` | count, s | 蝕のない日付の数と、蝕なしの推定期間 |
| `step`, `shadow_step`, `fixed_sun_per_orbit` | s | 季節刻み、1 周内の走査の刻み、太陽固定の近似を示すフラグ |
| `series` | rad, s | 時間に対する β 角、本影、半影 |
| `parent_shadow` | — | 中心天体の親の天体が影を落とす（月周回の）ときだけ。`body`（親の天体）、`scan_step`、`windows`、`events`、`longest` |
| `parent_shadow.events[]` | date, s | `start`、`end`、`duration`（続く蝕の長さ。1 周を超えることがあります）、`umbra`、`penumbra`、`parent_shadow`・`parent_umbra`（親の天体の影・本影の中にいた時間）、`shadowed_by`（影を落とした天体。中心天体と親の天体） |

### 検査と判定

判定はありません。太陽中心の軌道と、正でないミッション期間は入力エラーです。`mission_duration` の要求がない場合と、軌道が要素の軌道でない場合は、不足入力として報告します。

### 計算例

デモの高度 550 km の太陽同期軌道とミッション期間 31,557,600 s です。

| 量 | 式 | 値 |
|---|---|---|
| $\beta$ の範囲 | (4) | 0.281730 rad（2027-06-02）から 0.454015 rad（2028-02-10） |
| 最長のサンプル | (6) | 2027-06-02T00:00:00Z、$\beta=0.281730$ rad、本影 2099.02 s、半影 17.59 s、合計 2116.62 s |
| $\rho$、$\cos\rho$ | — | $\arcsin(6378137/6928137)=67.016^\circ$、$\sqrt{a^2-R^2}/a=0.390475$ |
| $\varphi$ | (7) | $\cos\beta=0.960575$ なので逆余弦の引数は $0.390475/0.960575=0.406501$ となり、$66.015^\circ$ |
| $T_\mathrm{cyl}$ | (7) | $P=5738.99$ s で $P\varphi/180^\circ=2104.8$ s |
| 本影、本影と半影の合計 | (7) | 太陽の視半径 $\alpha=0.2633^\circ$（1.012 AU のとき）で、本影は $\rho-\alpha$、半影は $\rho+\alpha$ で終わります。$\rho$ をこれらに置き換えると 2096.0 s と 2113.6 s |

手計算は固定した円軌道と太陽の角半径の近似です。伝播した軌道で式 (3) の接触を求めた値との差は約 3 s です。

### 限界

- 親の天体の影は、親の赤道半径の球で、大気による拡大は含みません（月食の目録は少し大きい影を使うので、皆既の時間は目録のほうがやや長くなります）。数える影を落とす天体は 1 つだけで、複数の天体による同時の遮り（中心天体のほかの衛星、地球周回機への月の影）は数えません。
- 親の天体による蝕は、日付ごとの表、`longest`、`max_eclipse_duration`、電源サイジングの周期的な蝕には入らず、`parent_shadow` にあります。ケースの `epoch` をその蝕の中に置いた時系列の解析は、時系列の日照率を通じて蝕を示します。
- 軌道上の探索は、影の余裕の隣り合う極値が走査で分かれることを前提とします。最長の蝕の日付の分解能は季節刻みで決まります。
- 積分窓の長さはケプラー周期 $P$ です。$J_2$ による平均近点角の永年変化で、高度 550 km では平均近点角が一周する時間と積分窓の長さに数秒の差が生じます。

### 検証とソース

`orbit/eclipse_season/tests.rs` の `cylindrical_shadow_matches_hand_calculation` が $\beta=0^\circ,30^\circ,60^\circ$ で式 (7) を確認し、円錐影の本影が 30 s 以内で一致することも確認します。`no_eclipse_above_critical_beta` は、$|\beta|>\arcsin(R/a)$ で蝕が見つからないことを確認します。
親の天体の探索は `orbit/eclipse_season/tests.rs` で検証します。`lunar_eclipse_umbra_time_is_within_the_hand_calculated_bounds` は、2029-06-26 の皆既月食（極大 03:23:22 TD、本影食分 1.8436、皆既の長さ 101.9 min。NASA の [Five Millennium Catalog of Lunar Eclipses](https://eclipse.gsfc.nasa.gov/LEcat5/LE2001-2100.html) の LE2001-2100 のページ。執筆時に読みました）と高度 100 km の月の極軌道を使います。月の距離 $x$ での本影の半径は $R_u=R_E-x(R_\odot-R_E)/D$（$x=373{,}263$ km で 4,658 km、平均距離で約 4,600 km）、月が軸を横切る速さは $v=982$ m/s で、本影の中にいる時間は、軌道（半径 $r=R_M+h$）がまるごと入る間の $2(R_u-r)/v=5{,}744$ s 以上、軌道のどこかが入りうる間の $2(R_u+r)/v=13{,}228$ s（中心を通る弦）以下です。プログラムの値は 7,957 s で、皆既の 101.9 min（6,114 s）より長く、この幅に入ります。軌道自身の運動（1.6 km/s）が月による遮りと入り混じるので、通過の幾何を決めずにこれより狭い幅は出せません。`season_events_agree_with_the_timeline` は、1 年ぶんの蝕を、別の経路の時系列で 1 周より長く続く蝕の区間と突き合わせます。`shadow/parent/tests.rs` の `windows_contain_the_catalogued_lunar_eclipses` は、探索が目録の 2029 年の 2 件（2029-06-26 と 2029-12-20 の 22:43:12 TD）を含むことと、窓の外では月の中心が日照であることを確認します。
ソースは[解析](../../../crates/lib/analysis/src/orbit/eclipse_season.rs)、[親の天体の探索](../../../crates/lib/analysis/src/orbit/eclipse_season/parent.rs)、[影](../../../crates/lib/astro/src/shadow.rs)、[親の天体の影](../../../crates/lib/astro/src/shadow/parent.rs)、[β 角](../../../crates/lib/astro/src/orbit/beta.rs)です。

## orbit.decay 大気抵抗による高度低下と軌道維持

### 何に答えるか

推力を使わないときに軌道がどれだけ持つか、高度がどれだけの速さで下がるか、高度を保つのに必要な ΔV はいくらかを、低・中・高の太陽活動と、宇宙天気の表があればその日付どおりの活動について見積もります。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 軌道、質量、抗力面積 | 軌道平均の低下率 (8) | 寿命、再突入日 | `near_circular` |
| 太陽活動 | 維持の ΔV (8) | 低下率 $-\dot a$、高度履歴 | `lifetime_vs_mission` |
| 維持期間、許容高度低下 | 維持寿命 (9) | 年間 ΔV $\Delta v_\mathrm{yr}$ | `propellant_life` |
| 推薬 | | 維持寿命 $T_\mathrm{hold,life}$ | `max_lifetime` |

### 入力

`decay` のキーは `conditions/orbit.toml` にあります。$Y=31557600$ s は 1 ユリウス年です。

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 地球周回の要素軌道、質量 | $m$ | kg | 有効な `[orbit]`、部品の質量特性 | 必須 |
| 抗力面積 | $A$ | m² | `decay.drag_area` または寸法を持つ部品の箱 | 箱の全方向の平均投影面積。追尾の関節があれば角度でも平均 |
| 抗力係数 | $C_\mathrm D$ | 1 | `analysis.aocs.drag_coefficient` | 2.2 |
| 積分期間、再突入高度 | $T_\mathrm{span}$、$h_\mathrm{entry}$ | s、m | `decay.span`、`decay.reentry_altitude` | 25 ユリウス年、120,000 m |
| 許容高度低下、維持期間 | $b$、$T_\mathrm{hold}$ | m、s | `decay.band`、`input = "mission_duration"` の要求 | 連続維持、1 ユリウス年 |
| 廃棄寿命の上限 | $T_\mathrm{max}$ | s | `orbit.decay` の判定基準 `max_lifetime` | 任意 |
| 推薬、スラスタ | — | kg、s | [推進解析](propulsion.md)。推進系の部品があってマヌーバがない設計では ΔV を求めません（後述） | 任意 |
| 日付別の太陽活動 | — | sfu、1 | 導入済みの `space_weather` データセット | プリセットは常に計算 |

### 式

抗力が軌道を縮めます。モデルは軌道エネルギーの損失を通して軌道長半径 $a$ を追跡し、$\dot a=2a^2(\mathbf v\cdot\mathbf a_\mathrm D)/\mu$ を、1 周を 12 点でサンプル化した二体軌道で平均し、その 1 周の平均を地球の自転の位相 3 点でさらに平均します（下記）。$\mathbf v$ は慣性速度で、抗力加速度 $\mathbf a_\mathrm D$ は地球とともに回る大気に対する相対速度で求めます（大気が回転せず密度が一定なら King-Hele の $\dot a=-\rho\sqrt{\mu a}/\mathcal B$ です）。
離心率、近地点引数、軌道傾斜角、抗力面積は固定し、$\Omega$ は式 (1) の $J_2$ の変化率で動かします。モデルが対象とするのは、高度およそ 180 km から 1,000 km の地球の近円軌道です。

抗力には NRLMSISE-00 の有効質量密度（`gtd7d`。異常酸素を含みます）を使います。密度は、10.7 cm 太陽電波フラックス $F_{10.7}$、その 81 日平均 $\bar F_{10.7}$（sfu）、Ap 指数で求めます。常に計算するプリセットは ECSS-E-ST-10-04C の表 6-3 の値で、低・中・高活動の $(F_{10.7},\bar F_{10.7},\mathrm{Ap})$ は $(65,65,0)$、$(140,140,15)$、$(250,250,45)$ です。

データセット `space_weather`（`fune data fetch space_weather`）が導入済みなら、日付別の条件 `dated` では入力の上書きを適用した後の軌道の元期から $\max(T_\mathrm{span},T_\mathrm{hold})$ まで、27 日ごとと期間の末尾のサンプルを使います。上書きで `dated_weather` を指定するとその列を使い、`null` を指定すると日付別の条件を省きます。

![高度低下と再突入](../../assets/figures/orbit-decay.svg)

*自然減衰では高度が再突入高度まで下がります。幅を指定した軌道維持では、高度が幅 $b$ だけ下がるたびに初期高度へ戻します。*

$\mathcal B$ は弾道係数（kg/m²）、$\rho$ は密度、$\boldsymbol\omega_\mathrm{Earth}$ は地球の角速度、$\mathbf v_\mathrm{rel}$ は大気に対する速度、山括弧は 1 周の平均、$\hat{\mathbf v}$ は速度の単位ベクトルです。

```math
\begin{aligned}
\mathcal B&=m/(C_\mathrm DA),&
\mathbf v_\mathrm{rel}&=\mathbf v-\boldsymbol\omega_\mathrm{Earth}\times\mathbf r,\\
\mathbf a_\mathrm D&=-\rho\|\mathbf v_\mathrm{rel}\|\mathbf v_\mathrm{rel}/(2\mathcal B),&
\dot a&=2a^2\langle\mathbf v\cdot\mathbf a_\mathrm D\rangle/\mu,\\
\dot V_\mathrm{hold}&=-\langle\hat{\mathbf v}\cdot\mathbf a_\mathrm D\rangle,&
\Delta v_\mathrm{yr}&=\Delta v_\mathrm{hold}\,Y/T_\mathrm{hold}
\end{aligned}\tag{8}
```

密度は地球の自転の位相（経度）にもわずかに依存します（NRLMSISE-00 の経度の項）。慣性空間で同じ軌道でも、1 周の平均は 1 日の周期でおよそ 0.4 % 揺れます。刻みの上限（10 日）は恒星日の整数倍に近いので、位相 1 点だけで刻みを代表させると毎回ほぼ同じ位相を引き、この揺れがうなりになって 25 年後の高度に 1 km ほどの偏りを残します。そこで、刻みの時刻を中心とする 1 日を等分した 3 つの位相で 1 周の平均を取ってさらに平均し、揺れを 0.09 % ほどに減らしています。刻みの上限は 10 日のままで、上限を半分にしても高度と寿命の変化は数 m にとどまります。

状態 $(a,\Omega,\Delta v)$ を固定刻みの Runge–Kutta 法で積分し（刻みは 1 刻みの高度低下が 1,000 m 以下になるように決め、10 分から上限 10 日に収め、日付別の宇宙天気のサンプルの境目で切ります）、近地点高度 $a(1-e)-R$ が $h_\mathrm{entry}$ に達する時刻が寿命です（期間内に再突入しなければ出力されません）。
$\Delta v_\mathrm{hold}$ は、抗力の進行方向成分を打ち消す ΔV の率 $\dot V_\mathrm{hold}$ を維持期間にわたって積分した値です。幅があるときは $a\le a_0-b$ で $a_0$ へ戻します（瞬時の引き上げで、回数を数えます）。
推薬が与えられる ΔV は、湿潤質量 $m_0$（乾燥質量に `propulsion.propellant` で効く搭載量、書いてあれば `propellant_mass` を足した値）、使える推薬量 $m_\mathrm p$、比推力 $I_\mathrm{sp}$ で決まります。比推力は、区分が `station_keeping` でスラスタを名指すマヌーバのうち最も低いものを使い、なければスラスタを持つ推薬群がちょうど 1 つの場合のその群を使います（決められなければ `station_keeping_thruster` が警告します）。

```math
\Delta v_\mathrm{avail}=I_\mathrm{sp}\,g_0\ln\frac{m_0}{m_0-m_\mathrm p},\qquad
T_\mathrm{hold,life}=\frac{\Delta v_\mathrm{avail}}{\Delta v_\mathrm{yr}}\,Y\tag{9}
```

### 出力

結果は条件ごと（`low`、`moderate`、`high`、利用できれば `dated`）に `cases` へ入ります。`used` は使った値で、`drag_area` とその出所 `area_source` のほか、面積を部品の箱から出し、関節がその箱を動かすときは、関節の角度の中での面積の最小と最大（`drag_area_joint_range`）を持ちます。

| 出力 | 単位 | 意味 |
|---|---|---|
| `lifetime`, `reentry_epoch` | s, date | 近地点が $h_\mathrm{entry}$ に達する時間と日付。期間内に達しなければ出力なし |
| `decay_per_day`, `initial_decay_rate` | m, m/s | 元期の 1 日あたりの高度低下と、元期の変化率 $-\dot a$ |
| `station_keeping` | m/s, s | 年間 ΔV と合計 ΔV、引き上げの回数と間隔、1 回あたりの ΔV、推薬寿命 |
| `weather_sources` | — | 日付別の列に含まれる F10.7 と Ap の出どころごとのサンプル数と、予測値や既定値を最初に使った時刻 |
| その他の出力 | | `decay_first_year`、`final_altitude`、`initial_density`、`series`、`used`（`fune analyze orbit.decay --json` を参照） |

導入した表から作った列を使った解析結果には、表の版 `space_weather` が含まれます。

### 検査と判定

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `near_circular` | — | — | $e>0.01$ |
| `lifetime_vs_mission` | 最短の寿命（再突入しなければ期間）をミッション期間で割って 1 を引いた値 | — | 最短がミッション期間を下回る場合と、それより短い期間で再突入しない場合 |
| `propellant_life` | 最短の維持寿命をミッション期間で割って 1 を引いた値 | — | 最短の維持寿命がミッション期間を下回る場合 |
| `max_lifetime` | $T_\mathrm{max}$ を寿命で割って 1 を引いた値 | 寿命が上限より長い場合 | 上限より短い期間で再突入しない場合 |
| `station_keeping_unplanned` | — | — | 推進系の部品があってマヌーバがなく、`propellant_mass` を書いていないタンクがある場合 |
| `unloading_propellant` | — | — | 湿潤質量に[計算できない RCS でのアンロードの推薬](propulsion.md)が入っていない場合。実際の ΔV はこれより小さく、`propellant_life` は `ok` ではなく警告になります。推進用のスラスタがなければ減衰は推薬を使わないので、`propulsion.propellant` を計算できなくても減衰は計算します |

抗力の質量 $m$ は、マヌーバの有無にかかわらず部品の乾燥質量で、推薬を含みません。推進系の部品があってマヌーバがない設計でも、マヌーバがないことを理由に止まりません。推薬が与える ΔV はマヌーバから決まるので求めず、`station_keeping_unplanned` がそのことと、タンクに書いた推薬の量（搭載量を書いていないタンクは 0 kg として数えます）を知らせます。搭載量を書いていないタンクがあり、マヌーバもないときは、そのタンクを名指しして警告にし、それ以外は情報です。タンクの搭載量は打ち上げの解析と同じ射影（`LaunchMass`）が読みます。

寿命の判定にはミッション期間が必要で、`max_lifetime` は `dated` があればそれを、なければ `moderate` を使います。近地点が再突入高度以下の場合と、中心天体が地球以外の場合は入力エラーです。

### 計算例

デモは質量 5.548 kg、$C_\mathrm D=2.2$、抗力面積 0.107722 m²（`SAP_PY` の関節の角度によって 0.107514 m² から 0.108376 m²）、高度 550 km の太陽同期軌道（2027-04-01）です。

| 量 | 式 | 値 |
|---|---|---|
| $\mathcal B$ | (8) | $5.548/(2.2\times0.107722)=23.410$ kg/m² |
| $\dot a$（高活動のプリセット） | (8) | $\rho=1.833\times10^{-12}$ kg/m³ と大気の回転の係数 $(1-\omega_\mathrm Ea\cos i/v)^2=1.0177$ から King-Hele の形で $-4.188\times10^{-3}$ m/s。プログラムは $-4.1924\times10^{-3}$ m/s を出力し、差は 0.12 % です（密度は 1 つの位相の値ではなく、地球の自転の位相で平均した 1 周の平均です） |
| `decay_per_day`、寿命（高活動） | — | 362.2 m、21,101,296 s = 244.23 d。`lifetime_vs_mission` の余裕は $244.23/365.25-1=-0.331$ で警告になります |
| 寿命（中活動） | — | 94,083,714 s = 2.98 年（再突入は 2030-03-24）、初期の低下量 66.54 m/日 |
| $\Delta v_\mathrm{yr}$ | (8) | 11.5452 m/s（中活動）、62.9759 m/s（高活動。維持の積分が元期の密度ではなく 1 年を通した密度を使うため、初期の変化率に 1 年を掛けた値より小さくなります） |
| $\Delta v_\mathrm{avail}$、$T_\mathrm{hold,life}$ | (9) | 137.570 m/s（スラスタ `EPT`、推薬 0.06526 kg）、$137.570/11.5452=11.916$ 年（中活動） |
| `max_lifetime` の余裕 | — | $25.0/2.98-1=7.39$（中活動のプリセット。この実行には日付別のデータがありません） |

### 限界

- 抗力のモデルは地球周回軌道だけが対象です。ほかの天体を回る軌道は対象外として返します（入力エラーではなく、不足入力 `conditions.orbit.central` です）。
- 軌道平均が前提とするのは、高度およそ 180 km から 1,000 km の近円軌道で、離心率、近地点引数、抗力面積は固定です（姿勢の変化は書く面積に含めてください）。部品の箱から出す面積は、姿勢則が 1 つの面を流れに向け続ける場合でも全方向の平均で、追尾の関節では可動範囲のどの角度も同じ重みで数えます。関節が複数あれば、それぞれの範囲を一緒に動かします。再突入の直前の数日は粗い結果です。
- 維持は積分した抗力と瞬時の引き上げで表し、推力の設計ではありません。スラスタ側の制約は検査しません。
- 太陽活動は一定のプリセットか、27 日間保持する表の値です。
- 積分の刻みの上限は 10 日です。結果がこの上限に左右されないのは地球の自転の位相の平均のおかげで、失った高度のおよそ 0.1 % の範囲に収まります（25 年の場合、上限を半分にしても数 m の変化です）。
- 箱による面積と抗力係数 $C_\mathrm D=2.2$（Vallado の 8.6.2 節）が、密度モデルとともに不確かさの大半を占めます。

### 検証とソース

`orbit/decay/tests.rs` の `equatorial_rates_match_king_hele_by_hand` は、赤道円軌道について、密度、$\dot a$、打ち消す推力を King-Hele の形に $10^{-5}$ で照合します。`orbit/decay/step_tests.rs` の `step_cap_does_not_change_the_result` は、刻みの上限を半分にして、最後の高度と寿命の変化が、実測した位相の揺れの残り（$\varepsilon$）に失った高度または寿命を掛けた値より小さいことを確認します（$\varepsilon$ は `averaging_earth_phases_removes_most_of_the_daily_swing` が測ります）。`structure/external_geometry/joint_mean.rs` は、関節のある面積を確認します（1 つの箱だけならどの角度でも平均の面積が変わらないこと、`fixed` の関節が回した箱の面積になること、15° の刻みが 5° の刻みと 0.1 % 以内で合うこと）。ほかの試験が面積の規則、公表値との桁、日付で引いた値、推薬群の選択を確認します。
ソースは[解析](../../../crates/lib/analysis/src/orbit/decay.rs)、[軌道平均](../../../crates/lib/analysis/src/orbit/decay/rates.rs)、[積分](../../../crates/lib/analysis/src/orbit/decay/simulate.rs)です。

## 参考文献

- O. Montenbruck and E. Gill, *Satellite Orbits*, Springer, 2000.
- D. A. Vallado, *Fundamentals of Astrodynamics and Applications*, 4th ed., 2013.
- D. King-Hele, *Satellite Orbits in an Atmosphere*, Blackie, 1987.
- J. M. Picone et al., *NRLMSISE-00 empirical model of the atmosphere: Statistical comparisons and scientific issues*, 2002. [論文](https://doi.org/10.1029/2002JA009430)
- R. S. Park et al., *The DE440 and DE441 Planetary and Lunar Ephemerides*, 2021. [論文](https://ssd.jpl.nasa.gov/doc/Park.2021.AJ.DE440.pdf)
- J. Meeus, *Astronomical Algorithms*, 2nd ed., 1998.
- ECSS-E-ST-10-04C, *Space environment*, 2008.
- D. L. Richardson, *Analytic construction of periodic orbits about the collinear points*, Celestial Mechanics 22, 1980.
