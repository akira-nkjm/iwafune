# 姿勢解析

姿勢軌道制御系（姿勢系）の解析は、概念設計で次の四つの問いに答えます。センサは太陽、中心天体、月に近づきすぎていないか。姿勢変更にどれだけ時間がかかるか。擾乱トルクはリアクションホイールをどのくらいの速さで飽和へ近づけるか。ホイールを空にするにはどれだけかかるか。FoV は視野、RW はリアクションホイール、MTQ は磁気トルカ、RCS はリアクション制御系（スラスタ）です。

| ID | 目的 | 主な入力 | 主な出力 |
|---|---|---|---|
| `aocs.sensor_fov` | 禁止角への天体の侵入を求めます | 軌道、姿勢則、センサの視線、禁止角 | 最小角、侵入区間 |
| `aocs.slew_time` | 静止間の姿勢変更時間を求めます | 慣性、ホイール、回転角 | 最も遅い軸、角速度のプロファイル |
| `aocs.rw_unloading` | 角運動量の蓄積とアンロード間隔を見積もります | 軌道、姿勢則、ホイールの上限、擾乱の入力 | 容量、周期成分の振幅、永年成分、アンロード間隔 |
| `aocs.unload_time` | 角運動量を捨てる時間を求めます | ホイールの上限、軌道、MTQ またはスラスタ | トルク、時間、推薬量 |

## 共通の前提

### 座標系・ケース・サンプル化

座標系と時刻は[軌道解析](orbit.md)の共通の前提に従います。ECI は中心天体を原点とする慣性系で、機体座標系は宇宙機とともに回ります。`boresight` や `spin_axis` のような部品の方向は部品座標で書かれており、有効な形態（ケースのフェーズの形態、なければ基本の形態）の取付の連鎖をたどって機体座標へ回します。部品の配置と質量特性も同じ形態から得ます。

ケースのモードが姿勢則を選びます。ケースを指定しないとき、`aocs.rw_unloading` と `aocs.sensor_fov` は `analysis.common.default_case` を使います。ケースの β 角は時間領域の解析と `aocs.unload_time` の磁場の平均で、軌道の RAAN を置き換えます。`aocs.slew_time` に軌道は要りません。時間領域の解析は刻み $\max(30, P/200)$ s で軌道をサンプル化します。$P$ は軌道周期（s）です。

姿勢系のモード表示では、姿勢に依存する解析を各モードの姿勢則で実行します。姿勢則を持たないモードでは、リアクションホイールとセンサ視野の解析が入力不足を報告します。表示した解析のどれかに入力不足、実行失敗、または違反があれば、CLI の終了コードは 1 になります。モードの無い設計では、どの解析も表示しません。`aocs.rw_unloading`・`aocs.unload_time`・`aocs.sensor_fov` の入力のうち、書かれているのに読めない値（知らない単位など）、軸がゼロか、範囲を走査できない（有限でない、最小が最大より小さくない、4 周より広い）可動の関節、読めても軌道に当てられない既定ケースの値（地球を回る軌道での `sun_distance` など）だけを一覧にし、1 つでもあれば終了コードは 1 になります。既定ケースの `sun_distance`・`beta`・`epoch` は、軌道を作れないとき（高度が書かれていないなど）も読みます。`epoch` が一回限りの軌道の期間に入るかは、その軌道を作れるときだけ確かめます。この表示は入力を確かめるだけで、軌道の数値伝播と関節の走査はしません。そのため、その計算自体の失敗は、解析を実行したときにだけ出ます。

| 解析 | 期間 |
|---|---|
| `aocs.rw_unloading` | 3 周です。太陽を回る軌道は 1 周です。一回限りの軌道は期間全体です（$P$ = 期間） |
| `aocs.sensor_fov`、`aocs.unload_time` の磁場の平均 | 1 周です。一回限りの軌道は期間全体です |

### 姿勢則

各モードの姿勢則は `analysis/aocs.toml` に `analysis.aocs.law.<MODE>.*` として書きます。フェーズは `phases.<ID>.law.<MODE>.*` でモードの項目全体を置き換えられます。キー `law` は必須です。そのほかのキーは機体座標のベクトル（またはクォータニオン）か、決まった語彙の名前で、省略できます。

| `law` | キー | 既定値 | 内容 |
|---|---|---|---|
| `sun_pointing` | `axis`、`secondary`、`secondary_reference`、`secondary_target` | +Z、+X、`orbit_normal` | `axis` を太陽へ向けます。`secondary` を副軸の基準（既定は軌道面法線 $\hat{\mathbf n}=\mathbf r\times\mathbf v/\lVert\mathbf r\times\mathbf v\rVert$）にできるだけ近づけます |
| `nadir_pointing` | `axis`、`along_track`、`secondary_reference`、`secondary_target` | +Z、+X、`velocity` | `axis` を中心天体の中心へ向けます。`along_track` を副軸の基準（既定は慣性速度 $\mathbf v$）にできるだけ近づけます |
| `body_pointing` | `target`、`axis`、`secondary`、`secondary_reference`、`secondary_target` | （`target` は必須）、+Z、+X、`velocity` | `axis` を天体 `target` へ向けます。`secondary` を副軸の基準にできるだけ近づけます。`target` が中心天体なら、同じ軸・基準の `nadir_pointing` と完全に同じ結果です |
| `inertial` | `orientation` | 恒等クォータニオン $(w,x,y,z)=(1,0,0,0)$ | 機体軸を ECI に対して固定します。副軸がないので、書かれた `secondary_reference` は読みません（`secondary_target` も要りません） |

`target` と `secondary_target` は天体で、軌道の `central` と同じ名前です（`earth`、`moon`、`sun`、`mercury`、`venus`、`mars`、`jupiter`、`saturn`、`uranus`、`neptune`）。`secondary_reference` は次のどれかです。

| `secondary_reference` | 副軸を近づける方向 |
|---|---|
| `sun` | 機体から太陽へ向かう方向です |
| `orbit_normal` | $\hat{\mathbf n}$ です |
| `velocity` | 慣性速度 $\mathbf v$ の方向です |
| `body` | 機体から天体 `secondary_target` へ向かう方向です |

`secondary_reference` は省略できます。省略すると各姿勢則は上の表の基準のままなので、既存のファイルと結果は変わりません。`along_track` は、別の基準を選んでも `nadir_pointing` の副軸の名前のままです（名前を変えないので、既存のファイルの意味は変わりません）。`sun_pointing` と `body_pointing` は `secondary` を使います。姿勢則が使わないキー（たとえば `sun_pointing` の `target`、`inertial` の `axis`）と、主軸と同じ天体を指す基準は、検査の警告（`setting.law_key`）です。`target` が無いとき、または `body` の `secondary_target` が無いときは、その姿勢則を読む解析の不足入力になります。

![円軌道に沿ったナディア指向則](../../assets/figures/aocs-attitude.svg)

*ナディア指向則では、主軸が局所鉛直に、副軸が速度に沿います。機体は 1 周に 1 回転し、第三の軸は軌道面法線に沿ったままです。*

二軸の姿勢則は TRIAD 法（`sat_astro::attitude::align_two_axes`）で作ります。主ベクトル $\mathbf a$ と副ベクトル $\mathbf b$ から、次の三つ組を作ります。

```math
\hat{\mathbf x}=\hat{\mathbf a},\qquad
\hat{\mathbf y}=\frac{\hat{\mathbf x}\times\mathbf b}{\lVert\hat{\mathbf x}\times\mathbf b\rVert},\qquad
\hat{\mathbf z}=\hat{\mathbf x}\times\hat{\mathbf y}.\tag{1}
```

機体側の三つ組は二つの機体軸（`axis` と、`secondary` または `along_track`）から、基準側の三つ組は主軸の向け先の方向と副軸の基準から作ります。回転は前者を後者へ写すので、主軸は厳密に合い、副軸は主軸に垂直な成分だけが合います。つまり副軸は、二つの基準方向が張る面の中で、副軸の基準の側を向きます。デモの `MISSION` 則（`axis` = +Z、`along_track` = +Y）では、円軌道で +Z がナディア、+Y が速度、+X が軌道面法線を向きます。

時刻 $t$ に機体から天体 $B$ へ向かう方向は、そのサンプルの時刻の暦から求めた中心天体に対する $B$ の位置から、中心天体に対する機体の位置 $\mathbf r$ を引いたものです。

```math
\hat{\mathbf d}_B=\frac{\mathbf p_B(t)-\mathbf p_C(t)-\mathbf r}{\lVert\mathbf p_B(t)-\mathbf p_C(t)-\mathbf r\rVert}.\tag{1a}
```

$\mathbf p_C$ は中心天体の位置です。$B=C$ なら分子は $-\mathbf r$（ナディアの方向）です。サンプルの太陽方向は、太陽についての同じ量です。

**特異な幾何。** 副軸の基準が主軸の向け先の方向と平行だと、TRIAD は決まりません（たとえば β = ±90° で太陽が軌道面法線に沿う場合、動径方向の軌道で速度がナディアに沿う場合、主軸の向け先と基準が同じ天体を指す場合）。どの姿勢則も、この場合を 1 か所（`attitude::pick_secondary`）で扱います。基準と主軸の向け先の方向のなす角の正弦が $10^{-6}$ より大きいときだけ基準を使い、そうでなければ次のうち使える最初のものに取り替えます。どれも使えなければ、主軸に垂直な任意の方向を使います。

| 副軸の基準 | 取り替え先（この順） |
|---|---|
| `orbit_normal` | 速度方向です |
| `velocity` | $\hat{\mathbf n}\times\hat{\mathbf d}$ です（$\hat{\mathbf d}$ は主軸の向け先の方向。軌道面内で主軸に垂直です） |
| `sun`、`body` | 軌道面法線、次に速度方向です |

取り替えても主軸は変わらないので、主軸の向きはどのサンプルでも正確です。

地上局を向く姿勢則と、姿勢から求めるアンテナの指向損失は、この姿勢則にはまだ含まれていません。

**計算例（`attitude::tests::slew_between_sun_and_body_pointing_is_the_hand_rotation_angle`）。** 地球まわりの円軌道で $\mathbf r=(7000,0,0)$ km、$\mathbf v=(0,7.5,0)$ km/s とします。$\hat{\mathbf n}=+Z$ で、太陽は $+Y$ にあるとします。`axis` = +Z、`secondary` = +X のとき、`sun_pointing` は機体軸 $(X,Y,Z)$ を ECI の $(Z,X,Y)$ へ写します。主軸は $+Z\to+Y$、副軸は $+X\to+Z$（軌道面法線は太陽にすでに垂直です）で、$Y=Z\times X\to Y\times Z=X$ です。同じ軸で `earth` を向く `body_pointing`（基準は `velocity`）は、$(X,Y,Z)$ を $(+Y,-Z,-X)$ へ写します。主軸は $+Z\to-X$（ナディア）、副軸は $+X\to+Y$（速度）で、$Y\to(-X)\times Y=-Z$ です。前者の姿勢から後者の姿勢への回転は、$X\to-Z$、$Y\to-X$、$Z\to Y$ です。この行列の跡は 0 なので、回転角は $\arccos((0-1)/2)=120^\circ$ で、テストは `Quat::angle_to` の値と照らします。

月周回機は 2 つ目の確認です（`orbit::central_tests::lunar_orbiter_pointing_at_the_earth`）。`body_pointing`、`target = "earth"`、`axis` = +Z、`secondary` = +X、`secondary_reference = "sun"` のとき、機体の +Z は全サンプルで $\hat{\mathbf z}\cdot\hat{\mathbf d}_\mathrm{Earth}=1$ を満たします。機体座標の太陽は $(\sin\varphi,0,\cos\varphi)$ です（$\varphi$ は機体から見た太陽と地球のなす角）。同じ軌道の `nadir_pointing`（月の中心）では、太陽の +Z 成分は $-\hat{\mathbf r}\cdot\hat{\mathbf s}$ になります。

### ホイールと方向別の容量

役割 `reaction_wheel` の部品は、`spin_axis`（部品座標）、`max_momentum` $h_{\max,i}$（N·m·s）、`max_torque` $\tau_{\max,i}$（N·m）を与えます。設定 `analysis.aocs.usable_momentum_fraction` $\kappa$（既定値 0.8、範囲は $(0,1]$）から、ホイール $i$ の使える角運動量は $h_i=\kappa\,h_{\max,i}$ です。軸が 3 次元を張れば、ホイールの台数は任意です。員数 `count` $N>1$ の部品は、同じ軸にある同一のホイール $N$ 台として扱い、姿勢変更とアンロード頻度の解析では 1 台の値を持つホイール $N$ 台として渡します（結果では `<部品>#1` から `<部品>#N`）。そのため下の行列 $W$ は 1 台につき 1 列になり、容量は $N$ 台を別の部品にした場合と同じです。アンロード時間は最大の 1 台で決まるので、`aocs.unload_time` は 1 台の値のままです。冗長（`redundancy`）がある部品は、ケースのモードの `active`（省略時は全台）の台数だけを数えます。モードで使える台数が 0 の部品（たとえば冷予備の `active = 0`）は含めず、`active` が `count` を超える指定は不足入力になります。`aocs.unload_time` も同じで、使える台数のあるホイールの部品ごとに 1 台の値を残します。磁気トルカとスラスタも同じ規則で、$N$ 台のダイポールは共通の軸に足し合わせ、推力は 1 台の $N$ 倍にします（トルク・力・推薬流量は台数に比例します）。使える台数が 0 の磁気トルカとスラスタは含めません。含めない部品の値は読まないので、その値が無くても読めなくても不足入力にはなりません。スラスタは蝕の中だけ噴射することがあるため、モードの割り当てでも、モードの蝕の上書きでも使える台数が 0 のときだけ含めません。噴射の状態にある warm 予備機は噴射するので、`active = 0` でも推力誤差の擾乱には残します（アンロードの推力には足しません）。リアクションホイールの部品は 1 台ずつのホイールに展開するので、使える台数が 256 を超える部品は展開せず、`count` の不足入力にします。磁気トルカやスラスタの部品があっても、モードで使える台数のあるものが 1 つも無ければ、`aocs.unload_time` は空の結果にせず不足入力（使える磁気トルカもスラスタも無い）にします。単位スピン軸を並べた $3\times N$ 行列を $W$ とすると、機体座標のベクトル $\mathbf b$（角運動量またはトルク）は、最小ノルム解で各ホイールへ配分します。

```math
\mathbf q=W^+\mathbf b,\qquad W^+=W^\mathsf T(WW^\mathsf T)^{-1},\qquad q_i=\hat{\mathbf a}_i\cdot(WW^\mathsf T)^{-1}\mathbf b .\tag{2}
```

単位方向 $\hat{\mathbf d}$ に対する配分 $q_i$ は無次元で、方向 $\hat{\mathbf d}$ に蓄えられる最大の角運動量は、最初のホイールが上限に達した時点で決まります。

```math
H_\mathrm{cap}(\hat{\mathbf d})=\min_{i:\,|q_i|>10^{-15}}\frac{h_i}{|q_i|}.\tag{3}
```

$h_i$ の代わりに $\tau_{\max,i}$ を使った同じ関数で、ある方向に出せるトルクも求められます。直交 3 台で $h_i=0.016$ N·m·s のとき、方向 $(1,1,1)/\sqrt3$ では $q_i=1/\sqrt3$ で、$H_\mathrm{cap}=0.016\sqrt3$ N·m·s です（`wheels.rs` の単体テスト）。

### 姿勢の解析が関節の可動範囲から取る値

`[joint]` を持つ部品は動くので、慣性と重心も動きます。`structure.mass_properties` は関節ごとの可動範囲にわたる範囲を報告します（[structure.md](structure.md)）。姿勢の解析は、これらの量に書かれた姿勢の値を使わず、その範囲から結果が大きくなる側、遅くなる側の値を使います。選び方は 1 か所にあります（`sat_analysis::structure::mass_properties::attitude`）。

| 使う解析 | 量 | 取る値 | 保守側である理由 |
|---|---|---|---|
| `aocs.slew_time` | 機体の $X$、$Y$、$Z$ まわりの慣性モーメント | 軸ごとに、可動範囲での $\mathbf J$ の対角成分の最大 | 姿勢変更の時間は $J=\hat{\mathbf e}^\mathsf T\mathbf I\hat{\mathbf e}$ とともに増えます。解析は機体の 3 軸を評価します |
| 重力傾斜トルク（`aocs.rw_unloading`） | 慣性テンソル | $\lambda_3-\lambda_1$ が最大になる標本のテンソル | トルク (6) は主慣性モーメントの差に比例します |
| 空力・太陽光圧のトルク、推力誤差（`aocs.rw_unloading`） | 重心 | 重心の箱（可動範囲での軸ごとの最小と最大。書かれた姿勢を含む）の頂点のうち、トルクが最大になる点 | トルクは腕に線形なので、最大は頂点で出ます。面では、腕は書かれた姿勢の重心からの書かれたずれで、圧力中心は機体に固定なので $\mathbf l+(\mathbf r_{\mathrm{cm},0}-\mathbf r_{\mathrm{cm}})$ になり、$\hat{\mathbf f}$ を力の向きとして $\lVert\mathbf l\times\hat{\mathbf f}\rVert$ が最大の頂点を取ります。推力誤差では $\lVert\sum f_i(\mathbf r_i-\mathbf r_{\mathrm{cm}})\times\mathbf F_i\rVert$ が最大の頂点を取ります |

結果には情報の判定が付きます（姿勢変更の時間は `joint_envelope_inertia`、アンロードの頻度は `joint_envelope_gravity_gradient` と `joint_envelope_arm`）。関節、可動範囲での最悪値を使ったこと、それが出る角度、書かれた姿勢の値を示します。値は書かれた姿勢の値より大きいときだけ取ります。範囲が何も変えないときは、そう述べます。`fixed` の関節は走査しません。書かれた `angle` を質量特性、スラスタ、部品の箱に同じように適用し、判定は付きません。`range` があれば、その外の角度は入力不足です。姿勢変更の時間とアンロードの頻度では、`structure.mass_properties` と同じくすべての `fixed` の関節が対象です。`aocs.unload_time` では、そのモードで休止していないスラスタを動かす関節と、スラスタでもアンロードするときは、質量のある部品を動かす関節だけが対象です。スラスタが休止しているのは、日照中も蝕の中も、稼働する台数が 0 で、噴射の状態の warm 予備機もいないときです。休止していないスラスタは、アンロードの推力に数えなくても確かめます。すべてのスラスタが休止していれば、どの関節も確かめません。書かれた姿勢という言葉は、この角度を含めて使います。関節が複数あるときは、同時に動かした角度の組み合わせの格子で最悪の値を探します。判定は、動いているすべての関節の角度を示し、`joint_envelope_combined` が組み合わせの刻みを示します。重力傾斜は主慣性モーメントの差が最大の標本の慣性テンソルを使いますが、トルクは主軸の向きにも依るので、テンソルのあらゆる向きに対する上限ではありません。関節 1 つの包絡は 5° 以下の刻みの格子で求めるので、サンプルの極値は真の極値よりわずかに小さいことがあります（刻みの誤差は [structure.md](structure.md)）。`aocs.unload_time` と `aocs.rw_unloading` の RCS の部分は、書かれた姿勢の重心のままです（それぞれの限界を参照）。

**駆動機構の上のパネル。** [structure.md](structure.md) の本体とパネルの設計（駆動機構の上のパネル）に、デモのホイール（$H=0.008$ N·m·s、$\tau=0.001$ N·m）と 90° の姿勢変更を当てます。$X$ まわりの慣性モーメントは、書かれた姿勢で $0.088333$ kg·m²、$\theta=\pm90°$ で $3.705$ kg·m² です。$Y$ まわりは書かれた姿勢の $3.6675$ が最大で、$Z$ まわりは $3.740833$ です。$X$ の 2 つの値はどちらも台形です（$H^2/(J\tau)=0.72$ と $0.017$ rad で、$\pi/2$ より小さい）。$T=\theta J/H+H/\tau$ は、書かれた姿勢で $25.344$ s、包絡で $735.475$ s です。主慣性モーメントの差は、$\theta=0$ で $3.740833-0.088333=3.6525$ kg·m²、$\pm90°$ で $3.740833-0.050833=3.69$ kg·m² と最大なので、重力傾斜のテンソルは $\operatorname{diag}(3.705,0.050833,3.740833)$ です。重心は半径 0.2 m の円の上を動くので、箱は $x,y\in[-0.2,0.2]$ m です。

## aocs.sensor_fov センサの視野と禁止角

### 何に答えるか

太陽、中心天体の縁、そのほかの明るい天体（地球周回では月、月周回では地球）が、センサの視線に禁止角より近づく時間が 1 周のどれだけを占めるか、またそれがいつ起こるかを求めます。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 軌道、姿勢則 | 機体座標の方向 | 最小角 | `intrusion:<sensor>:<body>` |
| 視線 | 角 (4) | 侵入の割合 | |
| 禁止角 | ゲート、フラグ | 侵入区間 | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 軌道、姿勢則 | — | — | 有効な軌道、ケースのモードの姿勢則 | 必須 |
| 視線 | $\hat{\mathbf b}$ | 1 | 役割 `star_tracker`、`sun_sensor`、`camera` の部品の `boresight` | 必須 |
| センサを動かす関節 | $\mathbf R(t)$ | — | センサか、センサを取り付けた部品の `[joint]`。則は形態の則、なければモードの則、なければ部品の則（[model.md §7.12](../model.md)） | なし（視線は書かれた姿勢のまま） |
| 太陽の禁止角 | $\theta_\mathrm{ex,Sun}$ | rad | `exclusion_sun` | なければ判定しない |
| 中心天体の禁止角 | $\theta_\mathrm{ex,limb}$ | rad | `exclusion_earth` | なければ判定しない |
| そのほかの明るい天体の禁止角 | $\theta_\mathrm{ex,body}$ | rad | `exclusion_moon`（地球周回の月にも、月周回の地球にも使います） | なければ判定しない |

`fov_half_angle` は出力に載せるだけで、どの判定にも入りません。明るい天体を視野から外したいときは、半角を禁止角に含めてください。`aocs.sensor_fov` を確かめる無次元の `at_most` の要求が、侵入の上限 $f_\mathrm{max}$（0 から 1）を与えます。`intrusion:<sensor>` では全天体を合わせた侵入、`intrusion:<sensor>:<body>`（`sun`、`earth_limb`、`moon`、`earth`）ではその天体だけの侵入を制限します。判定ごとに、当てはまる要求のうち最も厳しい上限が適用されます。視野や禁止角が書かれているのに読めないときは、未記入とはみなさず、センサを名指しする不足入力にし、直すまで解析は実行しません。判定に入らない `fov_half_angle` も同じです。

### 式

各サンプルで、機体座標の視線と各天体の方向の角を求めます。太陽は点で、中心天体は宇宙機から円盤に見える球です。$\hat{\mathbf s}$、$\hat{\mathbf g}$、$\hat{\mathbf m}$ を太陽、中心天体の中心（ナディア）、そのほかの明るい天体への単位方向、$r$ を中心天体の中心からの距離、$R$ をその半径（m）とします。角の単位は rad です。

```math
\theta_\mathrm{Sun}=\angle(\hat{\mathbf b},\hat{\mathbf s}),\qquad
\theta_\mathrm{limb}=\angle(\hat{\mathbf b},\hat{\mathbf g})-\arcsin\frac{R}{\max(r,R)},\qquad
\theta_\mathrm{body}=\angle(\hat{\mathbf b},\hat{\mathbf m})-\rho_\mathrm{body}.\tag{4}
```

$\theta_\mathrm{limb}$ の第 2 項は円盤の見かけの角半径です。

関節で動くセンサ（自分の `[joint]` か、取り付け先の部品の `[joint]`）の視線は、サンプルごとに回します。$\hat{\mathbf b}(t)=\mathbf R(t)\,\hat{\mathbf b}_0$ で、$\hat{\mathbf b}_0$ は書かれた姿勢での視線、$\mathbf R(t)$ は関節の角度の回転です。取付の連鎖に関節が複数あれば、親から子へ合成します。角度の則は、可動範囲と駆動の角速度の上限を含めて、電源と熱の解析と同じです（[model.md](../model.md) §7.12）。関節で動かないセンサの視線は一定で、結果は関節の有無によりません。

そのほかの明るい天体は、手で並べずに、軌道の中心天体から天体の表で決めます。中心天体の親（太陽でないとき。月周回の地球）と、中心天体を回る天然衛星（地球周回の月）です。中心天体からの位置は `CentralBody::position_eci_m` の差です。親は円盤で、$\rho_\mathrm{body}=\arcsin(R_\mathrm{body}/d)$（$d$ は宇宙機からの距離）を引きます。月周回で見る地球（角半径およそ 1°）は、中心天体と同じ扱いになります。衛星は点（$\rho_\mathrm{body}=0$）で、月は従来どおりです。太陽以外の親も天然衛星も持たない中心天体（たとえば火星）は、太陽と縁だけを調べます。禁止角はどれも属性 `exclusion_moon` を使います（入力の表を参照）。中心天体の縁は、中心天体が何でも名前 `earth_limb`、属性 `exclusion_earth` のままです（判定のキーとファイルのキーだからです）。ただし表示名は、その時点の軌道の中心天体に従います。地球周回は「地球の縁」、月周回は「月の縁」で、天体の語彙から作ります。出力が中心天体（`central`）を持つのは地球以外のときだけなので、地球周回の結果は変わりません。属性 `exclusion_moon` の表示名は、そのほかの明るい天体の禁止角とします（名前は変わりません）。

禁止角より小さい角は侵入で、ゲートが 2 つあります。太陽は照度係数が 0.5 以上のときだけ数え、そのほかの明るい天体は、その天体への線が中心天体を通らないときだけ数えます。縁は常に数え、縁の角が負なら視線は円盤の内側です。天体ごとの侵入の割合は、0/1 のフラグの全期間にわたる台形則の時間平均で、侵入区間はフラグが立ったサンプルの連続区間です。境界はフラグが変わるサンプル間の中点とし、観測期間の端で切ります。区間長の和は侵入の割合と観測期間の積に等しくなります。最小角は全サンプルで取ります。センサごとには、判定する全天体のフラグの和集合で同じことをします。

自機の部品で視線がさえぎられるかは、同じ `boresight` と `fov_half_angle` を読む[structure.cone_clearance](structure.md#structurecone_clearance-噴流と視野の遮り)が静的に判定します。2 つの解析は互いに入力になりません。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `sensors[].fov_half_angle` | rad | 参考として示す視野の半角 |
| `sensors[].targets[]` | rad、1、s | 天体ごとに、禁止角、最小角、侵入の割合、最長の侵入、侵入区間 |
| `sensors[].intrusion_fraction`、`intrusions` | 1、s | 天体の和集合での、期間に対する割合と統合した侵入区間 |
| `series` | rad | 軌道が調べる天体の角の時系列 `<sensor>:<body>`: `sun` と `earth_limb` は常に、続いて `moon`（地球周回）か `earth`（月周回） |

### 検査と判定

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `intrusion:<sensor>` | $f_\mathrm{max}/f_\mathrm{intrusion}-1$（上限があり、侵入の割合が正のとき） | $f_\mathrm{intrusion}>f_\mathrm{max}$ | 侵入の割合が正のとき（上限がない場合） |
| `intrusion:<sensor>:<body>` | 同じ。その天体の侵入の割合で計算 | 同じ | 同じ |

侵入の割合が上限以下なら `ok` です。上限がなければ、侵入が 0 のときに `ok` です。関節がセンサを動かすときは、情報の判定 `joint_pose` がそのセンサと関節を示します。

### 計算例

`fune -C <デモのコピー> analyze aocs.sensor_fov --json` を実行します。既定のケース `hot_imaging` は、550 km の太陽同期軌道（$a=6928137$ m、$P=5738.992815$ s）で `MISSION` モード（ナディア指向則、`axis` +Z、`along_track` +Y）を使います。スタートラッカ `STT` は視線が $-Y$ で、地球の禁止角は 0.4363323 rad（25°）です。ナディア指向則では $-Y$ が全サンプルでナディアに垂直なので $\angle(\hat{\mathbf b},\hat{\mathbf g})=\pi/2$ で、$R=6378137$ m です。

| 量 | 式 | 値 |
|---|---|---|
| $\arcsin(6378137/6928137)$ | (4) | 1.1696490 rad |
| $\theta_\mathrm{limb}=\pi/2-1.1696490$ | (4) | 0.4011474 rad（22.98°）。プログラムの最小値に一致 |
| 侵入区間と割合 | | 0 から 5738.992815 s、$5738.99/5738.99=1$（`Intrusion 100 % (limit 0 %)`、`violation`） |
| `STT` の太陽と月の最小角 | (4) | 1.0472 rad、0.9045 rad（禁止角 0.6981 rad、0.1745 rad） |

縁の角は禁止角 0.4363323 rad を下回るので、全サンプルにフラグが立ちます。`intrusion:STT` は設定された全天体の侵入を合わせるため、地球の縁だけで上限を超えます。`intrusion:STT:sun` と `intrusion:STT:moon` は 0 のままなので、デモの要求 `R_STT_SUN` と `R_STT_MOON`（上限 0 %）は満たされ、上限のない `intrusion:STT:earth_limb` は警告になります。太陽の最小角はケースの β 角（60°）に近く、視線が軌道面内にあるためです。

### 限界

- サンプルの刻みが短い区間の分解能を決めます。期間内側のサンプルだけにフラグが立つと、前後の刻みの半分ずつを数えます。期間の端のサンプルでは、隣の刻みの半分を数えます。
- 太陽と天然衛星（月）は点、縁と親（月周回の地球）は球で、方向は暦から得ます。月に円盤を持たせないのは、地球周回の結果を変えないためです（月の角半径はおよそ 0.26°）。
- そのほかの明るい天体として調べるのは地球と月だけです。ほかの惑星の大きな衛星や、太陽から見た惑星は調べません。
- 構造物による遮蔽は、ここでは扱いません。
- `max_rate` の無い関節は、どのサンプルでも則の角度にあるとします。駆動がその角度に届くまでの時間は扱いません。`max_rate` のある追尾の関節は、1 つ前のサンプルの角度から、その角速度に経過時間を掛けた分までしか動かず、最初のサンプルは則の角度から始めます。

### 検証とソース

`aocs/sensor_fov/tests.rs` が高度 500 km の縁の角を手計算（$\arcsin(6378.137/6878.137)$）で導き、太陽指向のセンサを照度の割合と照らし、判定の規則を確かめます。`aocs/sensor_fov/bodies_tests.rs` は月周回を手計算で確かめます。月から見た地球の方向と角半径 $\arcsin(R_\oplus/d)$、地球方向（円盤の内側）と反対向きのセンサ（侵入なし）、月に隠れる裏側の弧（周回の $2\arcsin(R_\mathrm{M}/r)/2\pi$）、地球周回の天体が変わらないこと、火星の周回です。`aocs/sensor_fov/joint_tests.rs` は、固定の関節を回した先の向きに書いたセンサと比べ、太陽追尾の関節で視線が太陽と 90° を保つこと、関節の連鎖を確かめます。主なソースは[解析](../../../crates/lib/analysis/src/aocs/sensor_fov.rs)、[射影](../../../crates/app/projection/src/aocs.rs)、[姿勢則](../../../crates/lib/astro/src/attitude.rs)です。

## aocs.slew_time 姿勢変更の時間

### 何に答えるか

ホイールのトルクと使える角運動量に制限された、機体の各軸まわりの静止間の回転にかかる時間を求め、最も遅い軸を報告します。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 回転角、慣性 | 方向別のトルクと角運動量 (3) | 軸ごとの時間 $T$ | `slew_time` |
| ホイール、使える割合 | プロファイルと時間 (5) | 最も遅い軸 | |
| 時間の上限 | | 最大角速度 $\omega_\mathrm{peak}$ | |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 回転角 | $\theta$ | rad | `analysis.aocs.slew_angle`（180° 以下） | 必須 |
| 慣性テンソル | $\mathbf I$ | kg·m² | 有効な形態の部品の質量特性。関節があるときは、対角成分は関節の可動範囲での最大（[共通の前提](#姿勢の解析が関節の可動範囲から取る値)） | 必須 |
| ホイール | $h_i$、$\tau_{\max,i}$ | N·m·s、N·m | ホイールの属性と `usable_momentum_fraction` | ホイールの値は必須、割合は 0.8 |
| 時間の上限 | $T_\mathrm{req}$ | s | `verify.analysis = "aocs.slew_time"`、`verify.check = "slew_time"`、`at_most` の要求 | なければ判定しない |

慣性テンソルは、部品の `size` と質量を持つ一様な直方体の慣性（対角は $m(b^2+c^2)/12$）を機体座標へ回し、平行軸の定理で重心まわりへ移して、部品について足したものです。`size` のない部品は質点で、部品の原点を箱の中心かつ部品の重心とします。設計の射影は機体の $X$、$Y$、$Z$ を評価するので、機体の各軸まわりの慣性モーメントが要り、関節があるときはそれぞれ可動範囲での最大を取ります。

### 式

宇宙機は固定した軸のまわりを、静止から静止まで回ります。その軸まわりにホイールが出せる最大のトルクで加速し、必要なら角運動量が許す最大の角速度で慣性回転し、同じトルクで減速します。ホイールの角運動量は 0 から始めます。結果はこのプロファイルでの最短時間で、最適化した操作ではありません。

![三角形と台形の角速度プロファイル](../../assets/figures/aocs-slew.svg)

*角速度が角運動量で決まる平らな部分に達するのは、台形のプロファイルだけです。*

単位軸 $\hat{\mathbf e}$ について $J=\hat{\mathbf e}^\mathsf T\mathbf I\hat{\mathbf e}$（kg·m²）とします。$\tau$ と $H$ は、ホイール群が $\hat{\mathbf e}$ に沿って出せるトルクと角運動量、つまり限度 $\tau_{\max,i}$ と $h_i$ を使った (3) の $H_\mathrm{cap}$ です。$t_\mathrm{a}$ を加速（と減速）の時間、$t_\mathrm{c}$ を慣性回転の時間、$\omega_\mathrm{peak}$ を最大角速度とします。慣性回転がなければ角度は $\theta=\tau t_\mathrm{a}^2/J$ で、ピークでのホイールの角運動量 $\tau t_\mathrm{a}$ は $H$ を超えられません。これから 2 つの場合に分かれます。

```math
(t_\mathrm a,t_\mathrm c,\omega_\mathrm{peak})=
\begin{cases}
\left(\sqrt{\theta J/\tau},\;0,\;\tau t_\mathrm a/J\right), & \theta J\tau\le H^2\quad\text{(triangular)}\\[4pt]
\left(H/\tau,\;\theta J/H-H/\tau,\;H/J\right), & \theta J\tau>H^2\quad\text{(trapezoidal)}
\end{cases}
\qquad T=2t_\mathrm a+t_\mathrm c .\tag{5}
```

2 つの場合は $\theta=H^2/(J\tau)$ で同じ $T=2H/\tau$ になるので、時間は連続です。台形では $T=\theta J/H+H/\tau$ です。3 つの軸すべてを評価し、最も遅い軸は $T$ が最大の軸です。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `axes[]`、`worst` | — | 軸ごとに、ラベル、軸ベクトル、プロファイル |
| `moment_of_inertia`、`torque`、`momentum` | kg·m²、N·m、N·m·s | その軸の $J$、$\tau$、$H$ |
| `accel_time`、`coast_time`、`time`、`peak_rate` | s、s、s、rad/s | $t_\mathrm a$、$t_\mathrm c$、$T$、$\omega_\mathrm{peak}$ |

### 検査と判定

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `slew_time` | $T_\mathrm{req}/T-1$（最も遅い軸） | $T>T_\mathrm{req}$ | なし |
| `joint_envelope_inertia`（関節のある設計） | — | —（情報） | なし |

`slew_time` は、設計に `slew_time` へ結びつけた `at_most` の要求があるときだけ出ます。`joint_envelope_inertia` は、慣性モーメントが大きくなった軸ごとに、関節、最大が出る角度、書かれた姿勢での値を示します。複数の関節を走査したときは `joint_envelope_combined` も加わり、組み合わせの刻みを示します。

### 計算例

`fune -C <デモのコピー> analyze aocs.slew_time --json` を実行します。回転角は 90°、つまり $\theta=\pi/2$ rad で、要求は 120 s です。3 台のホイールが $X$、$Y$、$Z$ にあり、0.01 N·m·s と 0.001 N·m、$\kappa=0.8$ です。どの機体軸でも 1 台のホイールがベクトル全体を受け持つので、$\tau=0.001$ N·m、$H=0.008$ N·m·s です。最も遅い軸は $X$ で、$J=I_{xx}=0.1127700671$ kg·m² です。

| 量 | 式 | 値 |
|---|---|---|
| $\theta J\tau$ と $H^2$ の比較 | (5) | $1.5707963\times0.1127700671\times0.001=1.7637\times10^{-4}>H^2=6.4\times10^{-5}$ で台形 |
| $t_\mathrm a=0.008/0.001$ | (5) | 8 s |
| $t_\mathrm c=\theta J/H-t_\mathrm a=0.1771388/0.008-8$ | (5) | 14.14235 s |
| $T=2(8)+14.14235$ | (5) | 30.14235 s（プログラム 30.1423509 s） |
| $\omega_\mathrm{peak}=H/J$ | (5) | 0.07094 rad/s |
| $Y$ 軸と $Z$ 軸の $T$ | (5) | 23.653 s、17.177 s |
| 120 s に対する余裕: $120/30.142-1$ | | 2.981 |

デモの太陽電池パドル `SAP_PY` は $Y$ 軸まわりに太陽追尾の関節（範囲 ±90°）を持つので、プログラムは軸ごとに関節の可動範囲での最大のモーメントを使います（判定 `joint_envelope_inertia`）。パドルを ±90° 回すと、幅 0.366 m が $Z$ 軸から $X$ 軸の側へ移り、$Z$ 軸まわりの $J$ が 0.044345 kg·m²（書かれた姿勢）から 0.046739 kg·m²（−90° のとき）に増えて、$T=17.177$ s（16.707 s ではなく）になります。$X$ 軸まわりの $J$ は変わらないので、最も遅い軸とその時間はそのままです。$Y$ 軸まわりの $J$ は 7 桁目だけが動きます（0.07971937 から 0.07971938 kg·m²）。

### 限界

- 両端で角速度が 0、軸が固定という前提です。軸間のジャイロ結合、軸をまたぐトルク、擾乱、ホイールの摩擦とトルクの立ち上がり、整定時間は含みません。
- 主軸でない軸まわりの姿勢変更は $J=\hat{\mathbf e}^\mathsf T\mathbf I\hat{\mathbf e}$ だけを使います。
- ホイールは始めに空とします。
- 関節があるときは、機体の各軸まわりの慣性モーメントを、可動範囲での最大にするので、格子の刻みの範囲で、その軸の姿勢変更の時間は上限側です。軸ごとに角度は異なります。複数の関節は組み合わせて探します（組み合わせの数の上限は [structure.md](structure.md)）。

### 検証とソース

`aocs/slew_time/tests.rs` が台形の場合の手計算（$J=0.1$ で 27.635 s）、三角形の場合の手計算（8.3554 s）、$\theta=H^2/(J\tau)$ での接続を確かめます。`structure/mass_properties/attitude/tests.rs` が関節のある場合の手計算を確かめます（共通の前提）。主なソースは[解析](../../../crates/lib/analysis/src/aocs/slew_time.rs)、[ホイール](../../../crates/lib/analysis/src/aocs/wheels.rs)、[質量特性](../../../crates/lib/analysis/src/structure/mass_properties.rs)です。

## aocs.rw_unloading RW アンロードの頻度

### 何に答えるか

擾乱トルクはホイールへ角運動量を送り込みます。周期的な部分が容量をどれだけ使うか、残りがどれだけの速さで積もるか、ホイールをどのくらいの頻度でアンロードすべきかを見積もります。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| 軌道、姿勢則 | 擾乱トルク、重力傾斜 (6) | トルクのピークと平均 | `momentum_capacity` |
| 慣性、面積、係数 | 角運動量の積分 (7) | $\lVert\mathbf H_\mathrm{sec}\rVert$、$H_\mathrm c$ | `torque_margin` |
| ホイール、使える割合 | 永年成分と周期成分の分離 (8) | 容量 $H_\mathrm{cap}$ | `unload_interval`、`environment_models` |
| ダイポール、スラスタ | 容量と間隔 (9) | 間隔 $T_\mathrm{dump}$ | `rcs_direction` |
| 関節、関節が動かす部品の質量 | 動く部品の角運動量 | $H_\mathrm J$、反トルク | `joint_drive` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 軌道、姿勢則、慣性 | $\mathbf I$ | kg·m² | 有効な軌道、ケースのモードの姿勢則、質量特性。関節があるときは、可動範囲で主慣性モーメントの差が最大になる姿勢のテンソル（[共通の前提](#姿勢の解析が関節の可動範囲から取る値)） | 必須 |
| ホイール、使える割合 | $h_i$、$\tau_{\max,i}$、$\kappa$ | N·m·s、N·m、1 | 共通の前提を参照 | ホイールは必須、$\kappa=0.8$ |
| 抗力、反射の係数 | $C_\mathrm D$、$C_\mathrm R$ | 1 | `analysis.aocs.drag_coefficient`、`srp_coefficient` | なければ項を省く |
| 面積、圧力中心のずれ | $A_\mathrm D$、$A_\mathrm R$、$\mathbf l_\mathrm D$、$\mathbf l_\mathrm R$ | m²、m | `analysis.aocs.aero_area`、`srp_area`、`cp_offset_aero`、`cp_offset_srp`（機体座標。書かれた姿勢の重心からのずれ）。関節があるときは、可動範囲で最悪の重心で腕を取ります | サンプルごとに、その時刻の関節の角度に回した部品の箱から |
| 残留ダイポール | $\mathbf m$ | A·m² | `analysis.aocs.residual_dipole`（機体座標） | 0 |
| スラスタ | $f_i$、$\mathbf r_i$、$\mathbf F_i$ | 1、m、N | 役割 `thruster` の部品、配置、状態 `on` にいる台数（`counted_states`: `count`・`active`・`redundancy` で稼働台と予備機を分ける）と時間の割合（日照中はモードの割り当て、モードが蝕の上書きを持てば蝕の中は上書き後の割り当てで数え、推力誤差のトルクは点ごとの日照率で両者を重ねます。関節の可動範囲があるときは、重ねるのを重心の箱の頂点ごとに行って最大のものを使うので、日照中と蝕のトルクを別々の頂点から取ることはありません） | なし |
| 太陽か地上局を追う関節 | $\dot\theta$ | rad/s | 有効な則の `[joint]` と、その `range`・`max_rate`（[model.md](../model.md) §7.12）、全部品の質量・外形・取付 | なし（駆動の反作用を考えない） |

係数がなければ項を省くので、$C_\mathrm D=2.2$ を仮定する `orbit.decay` とは異なります。

### 式

5 つの擾乱トルクを各サンプルで機体座標に合計し、ECI へ回して、ホイールが吸収すべき角運動量へ積分します。機体自身の角運動量 $\mathbf I\boldsymbol\omega$ は含めません。

**擾乱トルク（N·m、重心まわり）。** 重力傾斜（Wertz）は完全なテンソル $\mathbf I$ を使うので、主軸が傾いていればナディア指向則でもトルクが出ます。

```math
\boldsymbol\tau_\mathrm{gg}=\frac{3\mu}{\lVert\mathbf r\rVert^{5}}\,\mathbf r\times(\mathbf I\mathbf r).\tag{6}
```

残りの 4 つは、空力の抗力 $-\tfrac12\rho C_\mathrm D A_\mathrm D\lVert\mathbf v_\mathrm{rel}\rVert\mathbf v_\mathrm{rel}$（圧力中心に働く。静的な指数大気、Vallado 表 8-4、共回転する風、地球のみ）、太陽光圧 $\nu(S_0/c)(d_0/d_\odot)^2C_\mathrm RA_\mathrm R$（太陽の線に沿う。$S_0=1361$ W/m²、$\nu$ は円錐影の照度係数）、残留磁気 $\mathbf m\times\mathbf B$（$B_0=3.12\times10^{-5}$ T の傾いた中心ダイポールの磁場、地球のみ）、スラスタのずれ $\sum_i f_i(\mathbf r_i-\mathbf r_\mathrm{CM})\times\mathbf F_i$ です。[トルク](../../../crates/lib/analysis/src/aocs/disturbance.rs)を参照してください。

解析の入力で空力トルクに NRLMSISE-00 を選んだときは、[軌道の減衰](orbit.md)と同じく、異常酸素を含む抗力用の有効密度を使います。

面積 $A$ とずれ $\mathbf l$ は、書いた値か、風または太陽の方向に沿って投影した部品の箱の影絵から求めます。関節が動かす箱は、先にそのサンプルで有効な関節の角度へ回します。角度は取付の連鎖に沿って親から子へ合成します。角度の則は、可動範囲と駆動の角速度の上限も含めて、電源・熱の解析と同じです（[model.md](../model.md) §7.12）。`surfaces[]` は、サンプル全体での面積の最小と最大を報告します。

![投影した圧力中心に働く擾乱力](../../assets/figures/aocs-disturbance.svg)

*トルクの腕は、影絵の図心の重心からのずれのうち、流れまたは太陽の方向に垂直な成分です。*

**永年成分と周期成分。** $\boldsymbol\tau_\mathrm{ECI}$ を ECI での合計トルク、$t_j$ を周回 $j$ の開始境界のサンプル、$T_j=t_{j+1}-t_j$、$\Delta\mathbf H_j=\mathbf H(t_{j+1})-\mathbf H(t_j)$ とします。

```math
\mathbf H(t)=\int_0^t\boldsymbol\tau_\mathrm{ECI}(u)\,du \tag{7}
```

完全な 1 周で、角運動量は正味で増え（永年成分）、その増加のまわりを振動します（周期成分）。ホイールは周期成分の振幅を常に保持しなければならないので、永年成分には残りの容量が使えます。

![周期成分と永年成分の角運動量](../../assets/figures/aocs-momentum.svg)

*永年成分のトレンドと周期成分の振幅の和が使える容量に達したら、ホイールをアンロードしなければなりません。*

```math
\mathbf H_\mathrm{sec}=\frac1{N_\mathrm{orb}}\sum_j\frac{P}{T_j}\,\Delta\mathbf H_j,\qquad
H_\mathrm c=\max_j\max_{t\in[t_j,t_{j+1}]}\left\lVert\mathbf H(t)-\mathbf H(t_j)-\frac{t-t_j}{T_j}\Delta\mathbf H_j\right\rVert \tag{8}
```

**関節の駆動。** 駆動が部品を回すと、部品は機体に対して角運動量を持ちます。外からのトルクは働かないので全体の角運動量は変わらず、姿勢を保つにはホイールが逆向きの角運動量を持たなければなりません。$\boldsymbol\omega_i$ と $\mathbf v_i$ を動く部品 $i$ の機体に対する角速度と速度、$\mathbf I_i$ をその部品の重心まわりの慣性、$\mathbf r_\mathrm{cm}$ をそのサンプルでの機体全体の重心とすると、次のとおりです。

```math
\mathbf h_\mathrm J=\sum_i\left[\mathbf I_i\boldsymbol\omega_i+m_i(\mathbf r_i-\mathbf r_\mathrm{cm})\times\mathbf v_i\right],\qquad
\boldsymbol\tau_\mathrm J=-\frac{d\mathbf h_\mathrm J}{dt},\qquad
H_\mathrm J=\max_t\lVert\mathbf h_\mathrm J\rVert
```

関節の角速度は、2 つのサンプルの間の角度の変化をその時間で割ったものです。取付の連鎖では親から子へ合成します。駆動の加速の時間は入力に無いので、$\boldsymbol\tau_\mathrm J$ は解析の時間刻みにわたる平均です。ホイールは $\mathbf R\mathbf H-\mathbf h_\mathrm J$ を持ち、$\boldsymbol\tau+\boldsymbol\tau_\mathrm J$ を出します。駆動は機体の中で角運動量をやり取りするだけなので、永年成分は変わりません。

`range` のある追尾の関節は、太陽が裏へ回ると反対の端へ戻ります。`max_rate` があれば、その速さで戻ります。無ければ戻る速さが決まらないので、戻りを $\mathbf h_\mathrm J$ に入れず、判定 `joint_drive` が関節の名前を示します。`station_tracking` の関節が、見え始めた局へ向き直す回転も同じ扱いです。

**容量と間隔。** $\hat{\mathbf h}_\mathrm{sec}=\mathbf H_\mathrm{sec}/\lVert\mathbf H_\mathrm{sec}\rVert$、$\mathbf R_k$ をサンプル $k$ で ECI を機体座標へ回す回転とすると、容量は全姿勢にわたる方向別の容量 (3) の最小値です。

```math
H_\mathrm{cap}=\min_k H_\mathrm{cap}\!\left(\mathbf R_k\hat{\mathbf h}_\mathrm{sec}\right),\qquad
T_\mathrm{dump}=\frac{H_\mathrm{cap}-H_\mathrm c-H_\mathrm J}{\lVert\mathbf H_\mathrm{sec}\rVert}\,P . \tag{9}
```

追尾の関節が無い設計では $H_\mathrm J$ は 0 です。$H_\mathrm{cap}\le H_\mathrm c+H_\mathrm J$ なら間隔は 0、$\mathbf H_\mathrm{sec}$ が無視できる大きさなら間隔は有限になりません。スラスタがあるときは、`aocs.unload_time` と同じ噴射の規則で、1 日分のアンロードを機体の正負の軸方向と対角方向をサンプルにして計算します。すべてのサンプルでアンロードが可能なら、最も推薬が必要なサンプルを `rcs_unloading.per_day` に示し、その推薬量が機体質量未満なら、$\Delta v$ に換算して `delta_v_per_day` に示します。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `disturbances[]` | N·m | 各トルクのピークと平均 |
| `secular_per_orbit`、`cyclic_amplitude`、`capacity` | N·m·s | $\lVert\mathbf H_\mathrm{sec}\rVert$、$H_\mathrm c$、$H_\mathrm{cap}$ |
| `unload_interval`、`unloads_per_day`、`first_saturation` | s、1/d、s | $T_\mathrm{dump}$、その回数、上限を超えた最初のサンプル |
| `joint_drive`（追尾の関節のある設計） | N·m·s、N·m、rad/s | $H_\mathrm J$、$\lVert\boldsymbol\tau_\mathrm J\rVert$ の最大、関節ごとの最大の角速度 |
| そのほかの出力 | | `peak_momentum`（ホイールが持つ量。関節の駆動の分も入る）、`wheels[]`、`surfaces[]`、`rcs_unloading`、`series`（`--json` を参照） |

### 検査と判定

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `momentum_capacity` | $H_\mathrm c/H_\mathrm{cap}$（追尾の関節があれば $H_\mathrm J/H_\mathrm{cap}$ も） | 間隔が 0 | なし |
| `torque_margin` | $1/u_{\max}-1$（$u_{\max}$: トルクのピークと `max_torque` の比） | $<0$ | なし |
| `unload_interval`（ライブラリの要求） | 間隔/要求 − 1 | 要求を下回る | なし |
| `environment_models`（地球以外） | — | — | 大気や磁場がありモデルがない（火星、木星） |
| `rcs_direction` | — | アンロードできない方向があります。その方向を示し、推薬量と $\Delta v$ の見積もりは省きます | なし |
| `rcs_daily_time` | 1 日 / サンプル中の最長噴射時間 − 1 | あるサンプルで 1 日分を捨てるのに 1 日を超える噴射が必要 | なし |
| `joint_envelope_gravity_gradient`、`joint_envelope_arm`（関節のある設計） | — | —（情報） | なし |
| `joint_drive`（追尾の関節のある設計） | — | —（情報） | なし |

噴射時間の判定には最も時間がかかるサンプルを使います。推薬と $\Delta v$ の見積もりに使うサンプルとは異なることがあります。噴射が 1 日を超えても、見積もりは表示します。

`joint_drive` は、駆動の角運動量とトルクと、関節ごとの最大の角速度を示します。ほかの情報の判定は、使った関節と角度と値を、書かれた姿勢の値と並べて示します。複数の関節を走査したときは `joint_envelope_combined` も加わり、組み合わせの刻みを示します。

### 計算例

`fune -C <デモのコピー> analyze aocs.rw_unloading --json` を実行します。既定のケース `hot_imaging`（`MISSION`、ナディア指向則、β 60°）で、軌道はセンサの例と同じ、3 周、スラスタなしです。テンソルは $I_{xz}=-4.1878\times10^{-4}$、$I_{yz}=-6.2333\times10^{-4}$ kg·m² で、全サンプルで $\mathbf r_\mathrm{body}=-r\hat{\mathbf z}$ です。

| 量 | 式 | 値 |
|---|---|---|
| $3\mu/r^3=3\times3.986004418\times10^{14}/(6928137)^3$ | (6) | $3.595917\times10^{-6}\ \mathrm{s^{-2}}$ |
| $\lVert\boldsymbol\tau_\mathrm{gg}\rVert=3.595917\times10^{-6}\sqrt{(6.2333\times10^{-4})^2+(4.1878\times10^{-4})^2}$ | (6) | $2.7003\times10^{-9}$ N·m（プログラム $2.70033\times10^{-9}$） |
| 最大の項（残留磁気）のピーク | | $8.39\times10^{-7}$ N·m |
| $H_\mathrm{cap}$、$H_\mathrm c$、$\lVert\mathbf H_\mathrm{sec}\rVert$（$P=5738.992815$ s） | (8)、(9) | 0.0081138714、0.0011322300、0.0006282661 N·m·s |
| パドル `SAP_PY`（最大の角速度 0.0362 °/s）の $H_\mathrm J$、反トルクの最大 | | $1.5217\times10^{-6}$ N·m·s、$1.97\times10^{-9}$ N·m |
| $T_\mathrm{dump}=\dfrac{0.0081138714-0.0011322300-0.0000015217}{0.0006282661}\times5738.992815=11.1101\times5738.99$ | (9) | 63761.0 s、11.11 周 |
| 1 日あたりのアンロード $86400/63761.0$、容量に対する周期成分の割合 | (9) | 1.3551、14.0 % |
| `first_saturation`、ホイールのトルク余裕 | | null、1530（利用率 0.065 %） |

容量が 1 台のホイールの 0.008 N·m·s を超えるのは、最悪の姿勢で永年成分の方向の 98.6 % が 1 つのホイール軸に乗るためです。

機体の正負の軸方向に等しいトルクを出す RCS では、対角方向に捨てると 3 本が同時に噴射します。捨てる向きへの各スラスタのトルク成分は元の $1/\sqrt{3}$ です。軸方向に比べて噴射時間は $1/\sqrt{3}$ 倍、推薬は $\sqrt{3}$ 倍になります。

### 限界

- 永年成分の増加率は、角運動量 0 から始めた代表の周回から外挿したものです。
- 大気は太陽活動に依存しないので、抗力トルクは大きく外れることがあります。太陽光圧は係数 1 つで、磁場モデルは中心ダイポールです。
- 箱の影絵は面の近似です。
- 関節があるときの空力・太陽光圧・推力誤差の腕は、走査した範囲の重心の箱（共通の前提）で取ります。重心が実際にたどる経路より広い箱です。面積と圧力中心を出す関節の角度とは別に選びます。スラスタ（位置と向き）は、取付の連鎖にあるすべての `fixed` の関節の角度に回します（追尾の関節を載せているものも含みます）。スラスタには、追尾の関節そのものの回転は適用しません。ホイール、磁気トルカ、センサの向きは、どの関節でも回しません。
- 関節の駆動の反トルクは時間刻みにわたる平均なので、モータの加速の短いピークは入りません。関節が動き出すときと止まるときの値は刻みで変わります。機体の角速度と、関節の角度で変わる慣性との積は、機体の $\mathbf I\boldsymbol\omega$ と同じく含めません。
- 地球以外の軌道では地球の大気と磁場を評価しません。月周回では `environment_models` の判定が空力トルクと残留磁気トルクが 0 になる理由を示します。

### 検証とソース

`aocs/disturbance.rs` に各トルクの手計算があり、`aocs/rw_unloading/tests.rs` がアンロード間隔、対角方向の推薬と $\Delta v$、1 日を超える噴射時間を手計算で確かめます。`aocs/rw_unloading/geometry_tests.rs` は、箱 1 つと、追尾の関節に載せたパドルについて、面積・腕・トルクを手計算で確かめます。`aocs/rw_unloading/joint_drive/tests.rs` は、太陽を追うパドルの角運動量、角速度の上限がある戻りの反トルク、短くなる間隔を手計算で確かめます。ソースは[解析](../../../crates/lib/analysis/src/aocs/rw_unloading.rs)です。

## aocs.unload_time 角運動量のアンロード時間

### 何に答えるか

ホイールの使える角運動量を、磁気トルカとスラスタで捨てるのにかかる時間を見積もります。

<!-- flow -->
| 入力 | 式 | 出力 | 判定 |
|---|---|---|---|
| ホイールの上限、使える割合 | MTQ の有効ダイポールと時間 (10) | MTQ の時間 $T_\mathrm{MTQ}$ | `mtq_field_model` |
| MTQ の軸、ダイポール、平均磁場 | RCS の時間と推薬 (11) | RCS の時間 $T_\mathrm{RCS}$、推薬量 | `rcs_direction` |
| スラスタ | | サンプル中の最悪の方向 | `mtq_dipole`、`mtq_time`、`rcs_time` |

### 入力

| 量 | 記号 | 単位 | 設計データ | 既定値 |
|---|---|---|---|---|
| 捨てる角運動量 | $H$ | N·m·s | ホイールの最大の `max_momentum` × `usable_momentum_fraction` | ライブラリは明示した値も受け付ける |
| MTQ の軸、ダイポール | $\hat{\mathbf a}_i$、$m_i$ | 1、A·m² | 役割 `magnetorquer` の部品の `axis`、`max_dipole` | MTQ では必須 |
| 平均磁場 | $\bar B$ | T | 1 周で平均した地磁気の大きさ | 軌道から計算 |
| MTQ の有効率 | $\eta$ | 1 | `analysis.aocs.unload_dipole_fraction` | 0.5 |
| スラスタ | $F_i$、$I_{\mathrm{sp},i}$、$\mathbf r_i$、$\hat{\mathbf d}_i$ | N、s、m、1 | 役割 `thruster` の部品の `thrust`、`isp`、`direction` と配置、質量特性の重心 | RCS では必須 |

### 式

ダイポール $\mathbf m$ の磁気トルカは、$\mathbf B$ に垂直なトルク $\mathbf m\times\mathbf B$ を出し、$\mathbf B$ の向きは軌道に沿って変わります。解析はこれをシミュレートせず、トルクに平均の有効率 $\eta$（既定値 0.5、粗い値）を掛け、`aocs.rw_unloading` の傾いたダイポールのモデルによる軌道平均の磁場の大きさ $\bar B=\frac1P\int\lVert\mathbf B\rVert\,dt$ を使います。どの方向にも使えるダイポールは、MTQ 群の最も弱い機体軸のものです。RCS では、蓄えた角運動量に逆らうトルクを出せるスラスタをすべて、全推力で同時に噴射します。これはオンオフのスラスタでトルクを最大にする選び方です。パルス幅は調整せず、軸外のトルクと正味の力は打ち消さずに報告します。

$\hat{\mathbf a}_i$ を MTQ $i$ の単位軸、$\hat{\mathbf e}_k$ を機体の単位軸とします。$\hat{\mathbf h}$ を蓄えた角運動量の単位方向、$\hat{\mathbf d}=-\hat{\mathbf h}$ をトルクを働かせるべき方向とします。スラスタのトルクは $\boldsymbol\tau_i=(\mathbf r_i-\mathbf r_\mathrm{CM})\times\mathbf F_i$（N·m）、$\dot m_i=F_i/(I_{\mathrm{sp},i}g_0)$ は質量流量（kg/s）です。

```math
m_\mathrm{eff}=\min_{k\in\{x,y,z\}}\sum_i m_i\,|\hat{\mathbf a}_i\cdot\hat{\mathbf e}_k|,\qquad
T_\mathrm{MTQ}=\frac{H}{\eta\,m_\mathrm{eff}\,\bar B}\tag{14}
```

```math
T_\mathrm{RCS}=\frac{H}{\sum_i\max(0,\boldsymbol\tau_i\cdot\hat{\mathbf d})},\qquad
m_\mathrm{used}=T_\mathrm{RCS}\sum_{i:\,\boldsymbol\tau_i\cdot\hat{\mathbf d}>0}\dot m_i .\tag{15}
```

和 $\sum_i m_i|\hat{\mathbf a}_i\cdot\hat{\mathbf e}_k|$ は、機体軸 $k$ に沿った双極子成分の最大値です。解析では最も弱い機体軸の値を $m_\mathrm{eff}$ に使います。周回数は $T_\mathrm{MTQ}/P$ です。ライブラリの入力で方向を省略すると、機体の正負の軸方向と対角方向 $(\pm1,\pm1,\pm1)/\sqrt{3}$ をサンプルにします。`worst` は時間が最長のサンプルです。正のトルク成分を持つスラスタがない方向の時間は無限大と数えます。同じ時間のサンプルが複数あれば、`directions` の最後にあるものを報告します。中心天体に磁場のモデルがなければ MTQ は評価せず、RCS の結果はどちらの場合も残します。磁場がない天体（月、金星、火星）では MTQ で角運動量を捨てられず、モデルのない磁場（木星）は警告にとどまります。

### 出力

| 出力 | 単位 | 意味 |
|---|---|---|
| `momentum`、`usable_momentum_fraction` | N·m·s、1 | $H$ と $\kappa$ |
| `mtq` | T、A·m²、N·m、s | 平均、最小、最大の磁場、$m_\mathrm{eff}$、$\eta$、トルク $\eta m_\mathrm{eff}\bar B$、$T_\mathrm{MTQ}$、周回数 |
| `rcs.directions[]`、`rcs.worst` | N·m、N、s、kg | 方向ごとに、$\hat{\mathbf d}$ に沿ったトルク、軸外のトルク、正味の力、時間、推薬量、噴射するスラスタ |
| `mtq_field_gap` | — | 中心天体の磁場で評価できない理由と、RCS がサンプルの方向を補えるか |

### 検査と判定

| 判定 | 余裕 | 違反 | 警告 |
|---|---|---|---|
| `rcs_direction` | — | 最悪の方向で捨てられない | なし |
| `mtq_field_model`（中心天体の磁場で評価できない場合） | — | 天体に磁場がなく、RCS が評価したすべての方向でアンロードできない | 磁場はあるがモデルがなく、RCS が評価したすべての方向でアンロードできない |
| `mtq_dipole` | — | 最も弱い機体軸の双極子が 0 で、RCS が評価した方向を補えない | なし |
| `mtq_time`、`rcs_time`（ライブラリの時間の上限があるときだけ） | 上限/時間 − 1 | 時間が上限を超える。その方向で捨てられないときは余裕 −1 | なし |

`mtq_field_model` は、RCS が評価したすべての方向でアンロードできるとき `ok` です。月周回の機体に MTQ がありスラスタがない場合は違反を報告し、アンロード時間を出しません。有効双極子が 0 のときは `mtq` が空になり、RCS の評価は続きます。理由は `mtq_dipole` に示し、RCS が評価したすべての方向でアンロードできるときは `ok` です。設計の射影は時間の上限を与えません。

### 計算例

`fune -C <デモのコピー> analyze aocs.unload_time --json` を実行します。デモは $X$、$Y$、$Z$ に 0.2 A·m² の MTQ を 3 台持つので、$m_\mathrm{eff}=0.2$ A·m² です。角運動量は $H=0.01\times0.8=0.008$ N·m·s、$\eta=0.7$ です。軌道平均の磁場は $\bar B=3.745580\times10^{-5}$ T（最小 2.434、最大 $4.868\times10^{-5}$ T）です。デモにスラスタはないので、報告に RCS の部分はありません。

| 量 | 式 | 値 |
|---|---|---|
| $\eta m_\mathrm{eff}\bar B=0.7\times0.2\times3.745580\times10^{-5}$ | (10) | $5.2438\times10^{-6}$ N·m |
| $T_\mathrm{MTQ}=0.008/(5.2438\times10^{-6})$ | (10) | 1525.6 s = 25.4 min（0.266 周） |

### 限界

- 平均磁場の近似は、軌道に沿ったアンロードの配分をしません。$\eta$ は 1 つの数で、磁場の向きから計算していません。最も弱い軸の双極子は方向ごとの制御能力の近似です。
- 配置が非対称なとき、RCS の方向のサンプルの間にさらに厳しい方向がある場合があります。
- RCS の規則は、軸外のトルクと正味の力を打ち消さずに報告し、正味の力は速度の変化に換算しません。
- 捨てる角運動量は使える容量いっぱいのホイール 1 台分で、`aocs.rw_unloading` の蓄積した擾乱ではありません。
- 追尾の関節はこの解析を変えません。RCS のトルクの腕は書かれた姿勢の重心を使います。`fixed` の関節は、重心とスラスタに書かれた角度で適用します。腕が長いほど制御トルクが大きくなるので、可動範囲から取れる保守側の重心が 1 つに決まらないためです。

### 検証とソース

`aocs/unload_time/tests.rs` が MTQ の時間の手計算（30 µT で 3333.3 s）と RCS の時間と推薬（10 s、$1.6995\times10^{-4}$ kg）を確かめます。主なソースは[解析](../../../crates/lib/analysis/src/aocs/unload_time.rs)、[RCS](../../../crates/lib/analysis/src/aocs/unload_time/rcs.rs)、[スラスタのトルク](../../../crates/lib/analysis/src/aocs/thrusters.rs)です。

## 参考文献

- J. R. Wertz (ed.), *Spacecraft Attitude Determination and Control*, 1978（重力傾斜トルクと擾乱のモデル）。
- D. A. Vallado, *Fundamentals of Astrodynamics and Applications*, 4th ed., 2013（指数大気、表 8-4）。
- O. Montenbruck and E. Gill, *Satellite Orbits*, 2000（円錐影モデル）。
- B. Wie, *Space Vehicle Dynamics and Control*, 1998（静止間の姿勢変更）。
- G. P. Sutton and O. Biblarz, *Rocket Propulsion Elements*, 9th ed., 2016（ロケット方程式）。
- [設計モデル](../../model.md)。
