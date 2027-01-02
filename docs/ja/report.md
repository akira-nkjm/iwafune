# レポートの書き出し

`fune report export` は、設計データと解析から、設計レポートの表と図を書き出します。出力は**自分の Typst 文書**から取り込むファイルです。
本文は自分で書き、数値は iwafune が書きます。設計は何も変わらず、同じ設計からは毎回同じバイト列が出力されます（スナップショットテストで確かめています）。
PDF のビルド（`fune report build`）、LaTeX や CSV の断片、`reports/<ID>.toml`、GUI のボタンはありません。理由と、何があればこれらを足すかは[ロードマップ](roadmap.md)にあります。

## 使い方

```bash
fune report export                                  # every item, the default case, English, into exports/report/
fune report export --case hot_imaging --case cold_safe --lang ja
fune report export --item mass --item thermal-result --out build/report
typst compile exports/report/example.typ            # a complete example that includes every item
```

| オプション | 意味 |
|---|---|
| `--out <dir>` | 出力ディレクトリ。既定はプロジェクトルート下の `exports/report`。前回の書き出しが書いて今回は作られない図は削除されます（書いたものを `.fune-report-figures` に記録します。`figs/` に置いた自分のファイルは残ります。消すのは `figs/` 直下の `*.svg` だけで、消せなかった図は次の書き出しのために記録に残ります。今回の出力にある図と同じパスのファイルは、編集していても無条件に上書きするので、編集した図は先に別の場所へ移してください。同じパスに複数のハッシュを記録することがあり、内容がどれかと一致すれば消します。ファイルはどれも短い一時ファイル（`.fune-tmp-<pid>-<連番>`）へ書いてから名前を変えて置き、置き換えるファイルの権限は引き継ぎます。書き出しが途中で止まると `.fune-tmp-` で始まるファイルが残ることがあります。次の書き出しはそれに触れないので、手で消してください。出力先に `.fune-report-lock` と記録の一時ファイルを作るので、ファイルを作る権限が要ります）。 |
| `--case <ID>` | ケースに依存する項目に使う解析ケース（`cases/<ID>.toml`）。複数回指定できます。既定は解析の既定ケース（`analysis/common.toml` の `default_case`）を 1 回です。 |
| `--item <name>` | `mass`、`mode-power`、`power-channels`、`link-budget`、`thermal-result`、`thermal-history`、`power-history`、`orbit`、`ground-track`、`joints` のいずれか。複数回指定できます。既定はすべてです（`ground-track` は、フェーズ（フェーズが無い設計は設計の軌道）が地球か月のまわりを回るときと、軌道が 1 つも作れないときだけ、`power-channels` は、電源のネットに給電する部品か、空きの電源のポートを持つ PCDU があるときだけ、`joints` は、設計に `[joint]` を持つ部品があるときだけ）。 |
| `--lang ja\|en` | 見出し、キャプション、注記の言語（既定は `en`）。設計に由来する名前（部品、モード、ケース）は、書いたとおりに出ます。`example.typ` のセクション見出しにも同じ言語を使います。 |

同じ操作が `POST /api/v1/report/export` で、本体は `{ items?, cases?, lang? }` です。サーバーはファイルの内容（`files[].path` と `files[].content`、`revision`、`unavailable`）を返し、何も書き込みません。
CLI は、同じサービス関数が返したものを書き込みます。そのため両者は同じバイト列を出力し、この書き出しは「設計ファイルは Op だけを通して書く」ルールの例外を必要としません（書くのは設計ファイルではなく派生ファイルです）。
`exports/` は派生物です。`.gitignore` に入れて（デモは入れています）そのつど作り直すか、レビューで正確な表が必要ならコミットします。

## ファイル

```
exports/report/
  data.json        every exported table, figure summary and citable value (SI values and display strings)
  iwafune.typ      the Typst module (the same file for the same items; no language-dependent text; the joint functions are added only when `joints` is exported)
  example.typ      a document that includes everything that was exported
  figs/
    thermal-history-<case>.svg
    power-history-<case>.svg
    orbit-<central body>.svg            (earth, moon, sun and so on)
    ground-track-<central body>.svg     (earth, moon)
    joints-<case>.svg                   (only when `joints` is exported)
```

`data.json` の抜粋（デモの質量表）を示します。

```json
{
  "schema": 1,
  "revision": "b3:5e54…",
  "project": "IWAFUNE 6U (demo)",
  "lang": "en",
  "items": ["mass", "mode-power", "power-channels", "link-budget", "thermal-result", "thermal-history", "power-history", "orbit", "ground-track", "joints"],
  "cases": ["hot_imaging"],
  "tables": [
    {
      "item": "mass",
      "caption": "Mass budget",
      "columns": [
        { "header": "Item", "align": "left" },
        { "header": "Unit mass", "unit": "g", "align": "right" }
      ],
      "rows": [
        { "style": "group", "cells": [{ "text": "AOCS" }] },
        { "style": "body", "cells": [{ "text": "Reaction wheel, 10 mN·m·s class (RW_X)" }, …, { "text": "152", "si": 0.152 }] }
      ],
      "notes": ["Masses include the growth margin set per maturity. …", "Model revision: b3:5e54…"]
    }
  ],
  "figures": [{ "item": "thermal-history", "case": "hot_imaging", "file": "figs/thermal-history-hot_imaging.svg", "…": "…" }],
  "values": [{ "key": "part.RW_X.mass", "text": "152 g", "number": "152", "unit": "g", "si": 0.152 }]
}
```

行の `style` は `body`、`group`（見出し行）、`subtotal`、`total`、`margin` のいずれかです。セルの `si` は SI の数値で（テキストにはありません）、`detail` は値の下に出す短い注記です（電力表での部品の状態）。
入力が足りない表や図も、`unavailable` のテキスト（"Not available: missing inputs (…)"）を付け、行なしで出力されます。コマンドはそうした項目を "Not available because" の下に一覧し、書き出しの残りには影響しません。

## Typst から使う

```typst
#import "report/iwafune.typ": *

= Mass budget
The dry mass is #value("budget.mass.total"), of which the reaction wheels are #value("part.RW_X.mass") each.
#mass-table()
#power-channels(unit: "PCDU")

#link-budget(link: "uhf_down@TOKYO_GS")
#thermal-result(case: "hot_imaging")
#thermal-history(case: "hot_imaging")
#power-history(case: "hot_imaging")
#orbit-figure()
#ground-track(body: "earth")
#joint-table()
#joint-angle-history()
#joint-mass-table()
```

| 関数 | 項目 |
|---|---|
| `#mass-table()` | サブシステムごとの項目と、個数、単体質量、質量、成長マージン、マージンを含む質量。小計、合計、上限、マージン。推進剤を数えるときは推進剤と湿質量の合計 |
| `#mode-power-table()` | モードごとの部品（成長マージンなしの平均電力。その下に状態と時間の割合）。成長マージンなしと込みのモードごとの合計。異なる場合は蝕中の合計。ピーク |
| `#power-channels(unit: auto)` | 電源の分配器ごとの表（`unit: "PCDU"` で 1 台を選ぶ）。出力チャンネルごとに、電圧（安定化か非安定化か）、接続先の部品、ノミナルと最大の消費電力、補足を示します。[詳しくは](#電源のチャンネル) |
| `#link-budget(link: auto)` | リンク × 局ごとの入力表と結果表（`link: "<name>@<station>"` で 1 つを選びます）。キャプションにリンク、方向、局、帯域の表示名、周波数が出ます。地表の電力束密度とその限度の単位は dBW/m²（基準帯域あたり）、余裕は dB です |
| `#thermal-result(case: auto)` | 定常ケース（高温、低温など）ごとのノードの、最小、ケースにわたる最大、許容範囲（動作時。なければ最初の種類）、ノードの判定 |
| `#thermal-history(case: auto)` | 図。すべてのノードの温度を 1 つの軸に、蝕の帯（同じケースの `power.orbit_generation` から）、許容範囲を破線で示します（動作の範囲、なければそのノードにある最初の種類。凡例には使った種類を書きます） |
| `#power-history(case: auto)` | 図。発電と負荷、下限つきのバッテリー充電状態を、蝕の帯とともに示します。描くのは先頭のモードだけで、ケースにモードが複数あるとき（解析ケースのない設計）は、どのモードを描いたかをキャプションに書きます |
| `#orbit-figure(body: auto)` | 中心天体ごとの図（`body: "earth"`、`"moon"`、`"sun"` などで 1 つを選びます）。フェーズごとの軌道を、蝕（灰色の帯）、長さの目印、日付つきの出発・スイングバイ・到着の印とともに示します。惑星や月のまわりは決まった向きから見た平行投影で、天体に隠れる部分は点線です。太陽のまわりは J2000 平均黄道面で、惑星の軌道を破線の輪で示します。同じ軌道のフェーズは、元期だけが違うときも 1 本の線にまとめ、凡例に名前を並べます。灰色の帯は、まとめたフェーズすべての蝕です。周期的な軌道は 1 周分を描きます |
| `#ground-track(body: auto)` | 中心天体（地球か月）ごとの図。経度・緯度の地図に、フェーズごとの地上軌跡と蝕を示します。地球の地図には海岸線（Natural Earth 1:110m）と地上局も描きます |
| `#joint-table(case: auto)` | 関節（`joints` 項目）。`[joint]` を持つ部品ごとに 1 行で、軸（部品の座標系）、則、向ける方向か固定角、可動範囲（あれば駆動の角速度の上限も）、そのケースの軌道で使った角度の最小と最大（`power.orbit_generation` の `joint_angles`）を示します。形態やモードがその関節に与えた則は、部品の行のあとに 1 行ずつ足します。関節のある設計だけに書き出します |
| `#joint-angle-history(case: auto)` | 図（`joints` 項目）。計算した最初の軌道 1 周（繰り返さない軌道では、計算した期間の全体）での関節の角度（`power.orbit_generation` の系列 `joint:<部品>`。表の最小と最大は、計算した期間の全体での値です）を、蝕の帯と、書かれた可動範囲の破線とともに示します。描くのは、太陽電池か、太陽電池に影を落とす部品を動かす関節です。電源の解析が使う関節の無い設計では、代わりに「算出できません」の文が出ます |
| `#joint-mass-table()` | 走査した関節ごとの、可動範囲での重心（3 座標）と主慣性モーメント（3 つ）、および書かれた姿勢に対する主慣性モーメントの変化の最大（`structure.mass_properties` の `joint_sweeps`。`fixed` の関節は走査しません）。関節が複数あれば、同時に動かしたときの重心と機体の各軸まわりの慣性モーメントも（`joint_combination`） |
| `#value("<key>", unit: true)` | 本文用に、単位つきの 1 つの値。キー: `part.<ID>.mass`（1 台あたり）、`budget.mass.{total,limit,margin}`、`kpi.<analysis>.<kpi>[@<case>]` |
| `#value-si("<key>")` | その値の SI の数値 |
| `revision` | ファイルを書き出した設計のリビジョン（`fune status` と比べて、古い表を見つけます） |

`case: auto` は、書き出したすべてのケースを返します。書き出していないケースを指定すると、その旨のメッセージでコンパイルが止まります。各関数は種類が `table` か `image` の `figure` を返すため、自分の文書の番号づけと `@ref` が使えます
（キャプションは表の上、図の下に付きます。章ごとの番号づけは、自分の文書の設定しだいです）。`data.json` と図のパスは `iwafune.typ` から解決されるため、モジュールはどの文書からも取り込めます
（文書がモジュールのディレクトリの下にないときは、`typst compile` に広い `--root` を渡します）。Typst 0.15.1 で確かめています。`fune report export` の実行に `typst` は要りません。

## 電源のチャンネル

`#power-channels()` は、電源の分配器の出力がそれぞれ何に給電するかを示します。内容はすべて、設計のネットとポートから決まります。

- **分配器**: 電源のネットの `source` になっている部品か、役割が `pcdu` の部品です。電池と太陽電池は載せません。チャンネルの無い分配器の表は作りません。
- **CH**: ネットの `source` に書かれたポートで、番号の順に並べます（`OUT2` は `OUT10` より前）。どのネットにもつながっていない電源のポートは、空きのチャンネル「（空き）」になります。種別やカタログ品のポートの雛形にだけあるポートも数えるので、使っていない出力はそこに書いてください（`[ports]` に `OUT4 = "power"`）。ポートには向きが無いので、同じように書いた未使用の電源の**入力**も空きとして出ます。
- **電圧**: ネットの `rail` と、安定化か非安定化かです。後者はネットの `regulated` から取り、無ければレール電圧と供給元から決めます（[model.md](model.md) のネット）。
- **接続先**: ネットにつながる部品です。同じ名前の部品は 1 行にまとめます。つながる部品が別のネットへ給電していれば、その先の部品を「その先」に並べます。電池の先はたどりません。
- **ノミナル**と**最大**: 接続先とその先の部品の合計で、成長余裕を含みません。`power.mode_load` と同じ計算です。ノミナルはモードごとの平均の最大、最大は 1 つのモードで同時に取りうる最大です。日照中と蝕中は別々に比べます。変換の損失は含みません。複数のチャンネル（別の分配器のものも含みます）から給電される部品は、それぞれに全量を数え、注記に名前を出します。分配器が縦につながるとき（チャンネルが別の分配器へ給電するとき）は、同じ電力が両方の表に出ますが、この注記は付きません。ただし、部品が両方に直接つながるときは付きます。数えられなかった部品も注記に出します。
- **補足**: ネットの `note` です。

消費電力が計算できないときも表は書き出し、電力の欄を「-」にして、理由を注記に書きます。`source` の無いネットにつながるポートはチャンネルに数えず、注記に名前を出します（太陽電池の入力は注記も出しません）。

## 出力が従う規約

- 列見出しに単位を付け、1 列に 1 つの単位にします（`sat_units::format` の表示設定が、最小の値から選びます。電力と時間の列は最大の値から選びます）。数値は有効数字 3 桁です（`sat_units::format::format_number`）。
  リンクの表は、行ごとに量が違うので単位の列を持ちます。温度はシステム雑音温度（K）を除いて °C です。
- 表ごとに、成長マージンを含むかどうかと、マージンの測り方を示します（表の下の注記と、行のラベル）。
- ケースに依存する項目ではキャプションにケースを、すべての表と図の下の注記と `data.json` にモデルのリビジョンを書きます。
- 軌道と地上軌跡の図はケースによりません。軌道ビューアのデータ（`fune orbit view`）を描き、軌道を作れないフェーズは図の下の注記に名前を書きます。軌道が 1 つも作れず、図が無いときも同じです。
- 値は解析とバジェットの結果で、書き出しの中で再計算はしません。判定は解析の判定です。
- 図は素の SVG です。白い背景、細い軸、モノクロでも区別できる線のスタイル（色を先に使い、足りなくなると破線のパターン。`fune_report::palette`）、本物の `<text>` による文字、小数 2 桁に固定した座標を使います。目盛りは軸の範囲内に置き、長い凡例のラベルは図の幅で折り返します。破線で示す制限値は有限のものに限ります。
  幅は 640 単位です（レポートの幅で約 160 mm）。

## 実装の場所

| 責務 | 場所 |
|---|---|
| データモデル、`data.json` の形 | `fune_report::model` |
| 見出し、キャプション、注記（ja/en） | `fune_report::labels` |
| SVG のグラフ | `fune_report::{chart, legend, ticks, svg, palette}` |
| 軌道と地上軌跡の図の SVG | `fune_report::{plot, globe}` |
| Typst モジュールと例 | `fune_report::typst`、`crates/app/report/src/template/iwafune.typ` |
| ファイルの配置 | `fune_report::files` |
| 解析から項目を作る処理 | `fune_service::report::{mass, power, channel, link, thermal, history, orbit, values}` |
| CLI、HTTP | `fune report export`、`POST /report/export`（`fune_service::report::export`） |
