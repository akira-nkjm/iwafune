# CLI ガイド

`fune` コマンドは設計プロジェクト（git で管理する TOML ファイルのディレクトリ）を読み書きし、解析とバジェットを実行して、結果を表示します。このページは作業ごとに構成しています。各作業について、コマンド、デモ衛星での実際の例、コマンドが何を変えるかを示します。すべてのコマンドの一覧はページの最後にあります。

例では[クイックスタート](quickstart.md)と同じく、デモプロジェクト（`fune init my-demo --demo`）のコピーを使います。ほとんどの編集は `--dry-run` で示します。`--dry-run` は差分を表示するだけで何も書き込まないので、コピーを変えずに試せます。長い出力は `…` で省略しています。パスはプロジェクトからの相対パスで示します。

`fune --help` はコマンドの一覧を、`fune <command> --help` は 1 つのコマンドのオプションを表示します。このページとヘルプの内容が食い違うときは、ヘルプが正しい内容です。

目次

- [グローバルオプション](#グローバルオプション)
- [プロジェクトを作って調べる](#プロジェクトを作って調べる)
- [値を読み書きする](#値を読み書きする)
- [部品とカタログ](#部品とカタログ)
- [モードとシーケンス](#モードとシーケンス)
- [ケース、フェーズ、形態](#ケースフェーズ形態)
- [要求](#要求)
- [通信リンクと地上局](#通信リンクと地上局)
- [マヌーバ](#マヌーバ)
- [ネット、ハーネス、定義、図の配置](#ネットハーネス定義図の配置)
- [解析とバジェットを実行する](#解析とバジェットを実行する)
- [Op JSON を適用する](#op-json-を適用する)
- [検査、整形、取り消し](#検査整形取り消し)
- [設計文書を書き出す](#設計文書を書き出す)
- [データセット](#データセット)
- [共有カタログ](#共有カタログ)
- [エージェントスキル、更新、GUI](#エージェントスキル更新gui)
- [コマンド一覧](#コマンド一覧)

## グローバルオプション

次のオプションはすべてのコマンドで使えます。

| オプション | 意味 |
|---|---|
| `-C, --dir <DIR>` | プロジェクト。`fune.toml` があるディレクトリか、その下のディレクトリです。既定は現在のディレクトリです。`fune` は `fune.toml` を上のディレクトリへ向かって探します |
| `--json` | 表の代わりに機械可読の JSON を表示します |
| `--color <auto\|always\|never>` | 色の指定です。`auto` は、出力が端末でないとき、または `NO_COLOR` が設定されているときは色を付けません |
| `-h, --help` | コマンドのヘルプ |
| `-V, --version` | `fune` のバージョン |

設計に書き込むコマンドにはさらに 2 つのオプションがあります。

| オプション | 意味 |
|---|---|
| `--dry-run` | 変更されるファイルの差分を表示し、何も書き込みません |
| `--base-revision <REV>` | このリビジョンのあとで設計が変わっていたら、書き込みません（終了コード 3）。ほかの編集を上書きしてはならないスクリプト向けです |

`fune fmt` と `fune undo`・`fune redo` はファイルを変えますが編集ではないので、この 2 つのオプションを取りません。読むだけのコマンドにも、書き込むものがないので不要です。

### 終了コード

| コード | 意味 |
|---|---|
| 0 | 成功 |
| 1 | 設計または結果が不合格: チェックのエラー、不足している入力、実行の失敗、違反の判定 |
| 2 | 入力が不正、または見つからない |
| 3 | 競合: 設計が途中で変わった、または ID がすでにある |

警告ではコマンドは失敗しません。`fune check --deny-warnings` だけは例外です。

### JSON 出力

`--json` はすべてのコマンドで使えます。例として、プロジェクトの件数を示します。

```console
$ fune status --json
{
  "name": "iwafune-6u-demo",
  "root": "my-demo/.",
  "revision": "b3:5e54b14f210acafe01e4f5c5e43246567e0e32e81bd8f04f1978c00f7365bafd",
  "branch": "main",
  "schema": 2,
  "counts": {
    "parts": 38,
    "groups": 11,
    "modes": 4,
    "nets": 8,
    "harnesses": 2,
    "cases": 3
  },
  …
}
```

`--json` を指定した場合、引数の解析エラーは標準出力の `error` オブジェクトで返り、終了コードは 2 です。`--help` と `--version` は従来どおりテキストを表示します。

`--dry-run --json` で書き込むと、対応するコマンドが `cli` 配列に入って返ります。GUI の操作に対応するコマンドを知りたいときに便利です。

## プロジェクトを作って調べる

プロジェクトを作るには、`fune init [DIR]` を使います。ディレクトリと、その中に最小のプロジェクトを作ります。`fune.toml`、バジェットのファイル、モード 1 つ、`.gitignore` ができます。`git init` は実行しません。プロジェクト名はパスの最後の部分です。`--name` で指定もできます。すでに `fune.toml` があるディレクトリは拒否します。

```console
$ fune init my-sat
✔ Created project my-sat: my-sat/…
  fune.toml
  budget/allocation.toml
  budget/policy.toml
  modes/SAFE.toml
  .gitignore
Next:
  cd my-sat
  fune status
```

デモを作るには `fune init [DIR] --demo` を使います。空のプロジェクトの代わりに、`fune` に同梱されている 6U のデモ衛星を作ります。デモは自分のプロジェクト名を持つので、`--name` とは併用できません。`fune.toml` か、書き込むファイルのどれかがすでにあるときは、何も書き込みません。

```console
$ fune init my-demo --demo
✔ Created project iwafune-6u-demo: my-demo/…
  .gitignore
  analysis/aocs.toml
…
Next:
  cd my-demo
  fune status
  fune gui
```

概要とチェックには`fune status` と `fune check` を使います。`fune status` はプロジェクトが持つものを数え、診断の概要を示します。`fune check` は設計を検証します。

```console
$ fune status
iwafune-6u-demo
my-demo/.  branch main  rev b3:5e54b14f2
parts 38  groups 11  modes 4  nets 8  harnesses 2  cases 3
✔ Check: no problems
```

一覧と詳細の表示です。ほとんどの名詞に `ls` があります。

```console
$ fune part ls
 ID           Subsystem    Kind                  Definition          Count   Mass     Power         Operating temp
───────────────────────────────────────────────────────────────────────────────────────────────────────────────────
 BAT          power        battery               local/bat_2s2p          1    395 g             —   0 °C … 45.0 °C
 BUS_FRAME    structure    structure             —                       1    620 g             —   not set
 CAM          payload      camera                local/cam_ms_5m         1    920 g   6.80 W (on)   0 °C … 35.0 °C
 …
```

`fune part show <ID>` は1 つの部品のすべてをサブシステムごとにまとめて表示します。値とその出典、配置、ポートです。`fune catalog show <ITEM>`、`fune phase show <ID>`、`fune configuration show <ID>` も、それぞれの対象について同じことをします。ほかの一覧は `fune mode ls`、`fune net ls`、`fune harness ls`、`fune case ls`、`fune source ls`、`fune requirement ls`、`fune maneuver ls`、`fune kind ls`、`fune attr ls`、`fune units ls`、`fune setting ls` です。

## 値を読み書きする

`fune get` は値を読み、出どころを示します。`fune set` は値を書きます。`fune unset` は上書きを消します。

```console
$ fune get RW_X.mass
152 g  Override, em_test_2026_10, Measured
$ fune get RW_X.power --state on
600 mW  Catalog, Datasheet
```

値のパスは `<部品>.<属性>` です。状態ごとの値は `<部品>.<属性>.<状態>` です。値が状態ごとのときに `--state` を付けずに `fune get` を実行すると、すべての状態を表示します。`off 0 W / on 650 mW  Catalog, Datasheet` のようになります。

`fune set` は値を変え、出典と注記を指定すれば、それも書きます。

```console
$ fune set RW_X.mass "160 g" --source em_test_2026_10 --note "Flight unit" --dry-run
--- a/parts/aocs/RW/RW_X.toml
+++ b/parts/aocs/RW/RW_X.toml
@@ -5,10 +5,10 @@
 point = "RW_SLOT_X"

 [attr.mass]
-value       = 0.152
-unit        = "kg"
+value       = 160.0
+unit        = "g"
 from.source = "em_test_2026_10"
-from.note   = "EM measurement"
+from.note   = "Flight unit"

 [ports.PWR]
 net = "P12V"
✔ dry-run: 1 files would change (nothing written)
```

書いた単位（`g`）はそのままファイルに残ります。`fune` が書くファイルは常に正規の形なので、編集の直後でも `fune fmt --check` は成功します。

| オプション | 意味 |
|---|---|
| `--source <ID>` | 値の出典（`sources/` の ID）。存在する ID でなければなりません |
| `--at <TEXT>` | 文書内の場所。たとえば `"p.12 table 3"` |
| `--note <TEXT>` | 自由な注記 |
| `--min <VALUE>`, `--max <VALUE>` | 不確かさの下限と上限。値と同じ単位で書きます（異なる単位は拒否されます） |

既存の値に `fune set` を実行すると、値のレコード全体が置き換わります。値に出典と注記があり、それらをもう一度指定しないと、消えてしまいます。

```console
$ fune set RW_X.mass "160 g" --dry-run
--- a/parts/aocs/RW/RW_X.toml
+++ b/parts/aocs/RW/RW_X.toml
@@ -4,11 +4,8 @@
 on    = "PANEL_MZ"
 point = "RW_SLOT_X"

-[attr.mass]
-value       = 0.152
-unit        = "kg"
-from.source = "em_test_2026_10"
-from.note   = "EM measurement"
+[attr]
+mass = { value = 160.0, unit = "g" }

 [ports.PWR]
 net = "P12V"
✔ dry-run: 1 files would change (nothing written)
```

出典の記録を残すには、`--source` をもう一度指定します。`fune unset` は上書きを消し、カタログの値に戻します。

```console
$ fune unset RW_X.mass --dry-run
--- a/parts/aocs/RW/RW_X.toml
+++ b/parts/aocs/RW/RW_X.toml
@@ -4,12 +4,6 @@
 on    = "PANEL_MZ"
 point = "RW_SLOT_X"

-[attr.mass]
-value       = 0.152
-unit        = "kg"
-from.source = "em_test_2026_10"
-from.note   = "EM measurement"
-
 [ports.PWR]
 net = "P12V"

✔ dry-run: 1 files would change (nothing written)
```

### 値の書式

値はテキストで入力します。`fune` は属性や設定の定義に照らしてそれを読みます。型を指定する必要はありません。GUI の入力欄も同じ読み方をするので、ここで通る値は GUI でも通ります。

| 値の型 | 書き方 | 例 |
|---|---|---|
| 量 | 数値と単位。単位は属性の次元と一致しなければなりません | `"620 g"`, `"550 km"`, `"7.4 V"`, `"-20 degC"` |
| 単位のない数（割合、効率） | 数値だけ | `0.28` |
| 範囲 | `min .. max` と、最後に 1 つの単位。両端に単位を付けてもよいですが、同じ単位でなければなりません | `"-10 .. 50 degC"` |
| 3 成分のベクトル | 空白かカンマで区切った 3 つの数値。最後に単位を付けられます | `"0 0 1"`, `"100 100 20 mm"` |
| ノズル | `名前: exhaust x y z`。続けて任意で `position x y z 単位` と、単位を付けた `half_angle` をカンマで区切って書きます。ノズルの間は `;` | `"a: exhaust 0 0 -1, position 20 0 -50 mm, half_angle 20 deg; b: exhaust 0 0.6 -0.8"` |
| クォータニオン | 4 つの数値: w x y z | `"1 0 0 0"` |
| 曲線 | `x:y` の組と、括弧の中の単位（x の単位、`->`、y の単位） | `"0:480 10:360 20:150 (km^2/s^2 -> kg)"` |
| 真偽値 | `true` か `false` | `true` |
| 列挙、テキスト | 語またはテキストをそのまま | `sun_pointing`, `"Wheel X"` |
| 一覧の設定 | カンマで区切った語、または文字列の TOML 配列 | `"BAT_A, BAT_B"`, `'["BAT_A", "BAT_B"]'` |
| 時刻 | `HH:MM` | `"10:30"` |

実数の設定に入力した数値は実数として保存されます。`fune set conditions.orbit.eccentricity 0` は `eccentricity = 0.0` と書きます。`cases.<ID>.orbits` のような整数の設定には、整数を入力します。

`--dry-run` を使うと、値がどう保存されるかが分かります。範囲やベクトルの形を知るには、これがいちばん早い方法です。

```console
$ fune set RW_X.temp_op "-10 .. 50 degC" --dry-run
…
+[attr]
+temp_op = { min = -10.0, max = 50.0, unit = "degC" }
$ fune set RW_X.spin_axis "0 1 0" --dry-run
…
+[attr]
+spin_axis = { x = 0.0, y = 1.0, z = 0.0 }
```

単位を使う前に確かめるには、`fune units parse` で次元と SI の値を、`fune units ls` ですべての単位を表示します。

```console
$ fune units parse "18 mN*m*s"
 Input         Dimension         SI
────────────────────────────────────────────────
 18.0 mN·m·s   AngularMomentum   0.0180 m²·kg/s
```

`dBm` などの対数単位は、`units ls` の SI 換算欄に `—` を表示します。個別の値の換算には `units parse` を使えます。

テキストが誤っていると、何も書き込まれず、終了コードは 1 か 2 になります。

| 入力 | 結果 |
|---|---|
| 次元が違う量: `fune set RW_X.mass "160 m"` | "Unit m is Length, but attribute mass is Mass"（`unit.dimension`） |
| 単位のない量: `fune set RW_X.mass 160` | "Unit  is Dimensionless, but attribute mass is Mass" |
| 数値でないテキスト: `fune set RW_X.mass abc` | "Cannot parse unit: abc (Cannot read value abc)" |
| 2 つの数値のベクトル: `fune set RW_X.spin_axis "0 1"` | "Cannot parse unit: 0 1 …" |
| `true` でも `false` でもない真偽値: `fune set conditions.orbit.sun_synchronous maybe` | "Invalid input: Cannot read value maybe" |
| 値と異なる単位の `--min`: `--min "1 s"` | "The unit of --min / --max must be the same as the value: g" |
| 未知の出典: `--source nope` | "Source nope is not in sources/"（`ref.source`） |
| 未知の属性や部品: `RW_X.nothing`、`NOPE.mass` | "attribute definition not found: nothing"、"target not found: Part NOPE" |
| 列挙にない語: `analysis.aocs.law.NOMINAL.law foo` | "unknown variant foo, expected one of sun_pointing, nadir_pointing, body_pointing, inertial"（語彙にない天体名も同じです。`analysis.aocs.law.NOMINAL.target atlantis`） |
| テンソル | テキストでは入力できません。`fune apply` で JSON として渡します |
| 要求が持つ限度: `fune setting set analysis.power.dod_max 0.3` | 判定基準なので要求が持つこと、`fune requirement set` で編集する要求を示すメッセージが出ます |

ファイルとしては有効なので受け付けられ、`fune check` が警告する誤りもあります。たとえば `--min "100 g" --max "90 g"` は `value.uncertainty_order`（「The uncertainty does not satisfy min ≤ value ≤ max」）になります。自信がない編集のあとは、`fune check` を実行してください。

### 設定とレコード

`fune set` は設定も書きます。パスは `conditions.`、`analysis.`、`budget.` で始まります。たとえば `fune set conditions.orbit.altitude "550 km"` です（`fune setting set conditions.orbit.altitude "550 km"` と同じです）。`fune setting ls` はすべての設定を値とファイルつきで表示します。`fune setting unset <PATH>` は設定を 1 つ消します。

地球以外の要素軌道の昇交点は `raan` で指定します。その軌道に `ltdn` を書くと、`fune check` が `setting.not_applied` を報告します。

解析ケースのフィールドは `cases.<ID>.<field>` で書きます。フィールドは `label`、`description`、`mode`、`phase`、`side`（`nominal`、`min`、`max`）、`thermal_case`、`beta`、`orbits`、`sun_distance`、`epoch` です。変わるのは 1 つのフィールドだけなので、ケースの編集にはこの方法を使います（[ケース](#ケースフェーズ形態)）。

```console
$ fune set cases.hot_imaging.beta "45 deg" --dry-run
--- a/cases/hot_imaging.toml
+++ b/cases/hot_imaging.toml
@@ -2,5 +2,5 @@
 mode         = "MISSION"
 side         = "max"
 thermal_case = "hot"
-beta         = { value = 60.0, unit = "deg" }
+beta         = { value = 45.0, unit = "deg" }
 phase        = "NOMINAL_OPS"
```

ほかのレコードの集まりも同じ形で書きます。`<COLLECTION>.<ID>.<field>` で、集まりは `cases`、`maneuvers`、`requirements`、`harness`、`sources`、`phases` です。入れ子のフィールドは `.` でつなぎます（`requirements.<ID>.constraint.value`）。フェーズの見出しのフィールドは `label`、`order`、`start`、`end`、`duration`、`modes`、`configuration` で、たとえば `fune set phases.NOMINAL_OPS.duration "30 d"` と書きます。ない名前のフィールドは、その集まりにあるフィールドの一覧をつけて拒否されます。集まりと同じ ID の部品かグループが設計にあると（`harness` という名前の部品など）、その語で始まるパスは部品のパスとして読むので、`harness.power.on` はその部品の属性です。`fune set --help` も同じパスの形を挙げています。

`fune unset <COLLECTION>.<ID>.<field>` は、フィールドを 1 つ消します。

## 部品とカタログ

| コマンド | 内容 |
|---|---|
| `fune part add <ID> --catalog <ITEM> [--group <G>] [--count N] [--label L] [--mode-state S]` | カタログの項目から部品を追加します。`--kind <KIND>` を使うと、種類だけの空の部品を作ります。すべてのモードに行が追加され、既定は `off` です |
| `fune part rm <ID>` | 部品とモードの中のその行を削除します。ほかのファイルがまだ参照しているときは、エラーの一覧つきで拒否されます |
| `fune part rename <OLD> <NEW>` | 部品の名前を変えます。参照はすべて書き換わります |
| `fune part mv <ID> <TARGET>` | 部品を別のサブシステム、グループ、組立品へ移します。`aocs/RW` は、`aocs` の下のグループ `RW` へ移します。ない段はすべて作ります。最初の段もです（`a` がない設計で `--group a/b` と書くと、最上位にグループ `a` を、その下に `b` を作ります。`--group a` だけのときに `a` を作るのと同じです）。`part add --group` も同じ規則です。グループのパスの末尾が既存の部品だと断ります。`STT` が部品なら `aocs/STT` は、その部品が組立品に変わってしまうので拒否します（部品を組立品へ移すには、パスなしで組立品を指定します: `fune part mv GPS STT`）|
| `fune part rename-group` | フォルダの名前を変えます |
| `fune part place <ID> --on <PART> --point <P> --position "x y z mm" --rotation "rx ry rz deg"` | 搭載先と、相対位置・姿勢を設定します。`--body-pos` と `--body-rot` は機体の座標を使います。`--on` と一緒に書く（`fune part place RW_X --on PANEL_MZ --body-pos "10 20 30 mm"`）と、先に取り付け直し、新しい搭載先で位置を読みます。`--on` のあとに `--body-pos` を 2 つのコマンドで打ったのと同じファイルになります（`--on` だけのときと同じく、前の位置と姿勢は消えます）。`--configuration <ID>` は形態の姿勢を書きます。`--point` は `--on` と一緒に書きます（取付点は取付先のものです）。単独で書くと拒みます（取付を変えない `--configuration` のときは書けます） |
| `fune part mount-load <PART> --fastener-count 4 --allowable-shear "80 N" --allowable-tension "120 N" --ultimate-moment "2 N*m"` | 既存の `[mount.load]` を置き換えます。`--rm` で削除します。`fune part show` で確認できます。打ち上げ接点の許容値は `fune catalog set` で書きます |
| `fune part point <PART> <POINT> --position "…"` | 部品の搭載点を追加します（`--rm` で削除） |
| `fune part joint <PART> --axis "0 1 0" --law sun_tracking --track "1 0 0" [--angle "0 deg"] [--range "-180 .. 180 deg"] [--max-rate "0.5 deg/s"]` | 部品に 1 軸の関節（太陽電池パドルの駆動機構のような、書かれた姿勢の上に重なる回転）を付けるか、置き換えます。`--rm` で外します。`--law` は `sun_tracking`（`--track` を太陽に向ける）か `fixed`（`--angle`）です。`--max-rate` は追尾の関節が回る速さの上限で、書くと `power.orbit_generation` が追い付けない時間の割合と発電の減少（`joint_rate`）を報告します。電源解析では入射と影が関節に従い、質量特性は `fixed` の角度を使い、追尾の関節では可動範囲にわたる値も報告し、姿勢の解析はその範囲の最悪値を使います（`docs/ja/model.md` §7.12）。`fune part show` が関節を表示します |
| `fune part joint <PART> --mode <ID> --law fixed --angle "0 deg"` | 部品の関節の則を、1 つのモードの間だけ置き換えます。`--configuration <ID>` なら 1 つの形態の間だけです（形態の則がモードの則に勝ちます）。`--rm` は、そこに書いた則だけを外します。そのあと有効なのは、形態の則、なければモードの則、なければ部品自身の則です。軸・範囲・駆動の角速度の上限は部品のもののままです |
| `fune catalog add <ID> --kind <KIND> [--label …] [--maturity …] [--from-part <PART>]` | カタログの項目を追加します。ID には由来のカタログ名が付きます: `local/rw_30mNms` |
| `fune catalog set <ITEM> <PATH> <VALUE>` | 属性かフィールドを書きます: `mass`、`power.on`、`label`、`manufacturer`、`maturity`。`<ITEM>` はカタログ名を省けます（最初のローカルカタログとみなします）。品を含む `<PATH>`（`local/rw_10mNms.mass`）は、`<ITEM>` にカタログ名があってもなくても、同じ品なら受け付けます |
| `fune catalog unset`, `rm`, `rename`, `mv` | 値の削除、項目の削除（部品が使っている間は拒否されます）、名前の変更、カタログの別のディレクトリへの移動 |

`--body-pos` の単位には `mm` などの長さの単位を指定します。単位を省略すると m になります。位置を計算してから保存するまでに設計が変わると、終了コード 3 を返します。

熱解析の `joint_pose` は、関節に従う外部入力と、書かれた姿勢で扱う熱結合・形状を示します。 `aocs.sensor_fov` の `joint_pose` は、視線が関節に従うセンサを示します。

部品を追加して、変わるファイルを見てみます。

```console
$ fune part add FSS_2 --catalog local/fss_60 --group aocs --dry-run
--- a/modes/DOWNLINK.toml
+++ b/modes/DOWNLINK.toml
@@ -5,6 +5,7 @@
 [states]
 CAM     = { state = "off" }
 EPT     = { state = "off" }
+FSS_2   = { state = "off" }
 GPS     = { state = "on" }
 …
--- a/parts/aocs/FSS_2.toml
+++ b/parts/aocs/FSS_2.toml
@@ -0,0 +1 @@
+catalog = "local/fss_60"
✔ dry-run: 5 files would change (nothing written)
```

新しい部品はカタログの項目を指す 1 行のファイルで、質量、消費電力、制限値は項目から取ります。部品はどのモードにも `off` の行を持つので、モードのファイルも 4 つ変わります。名前の変更と移動は、参照をすべて整合させます。名前の変更をドライランすると、変わるファイルがすべて分かります。

```console
$ fune part rename GPS GPS_1 --dry-run
--- a/analysis/thermal.toml
+++ b/analysis/thermal.toml
@@ -32,7 +32,7 @@
 BAT      = ["BAT", "HTR_BAT"]
 BUS      = ["BUS_FRAME"]
 CAM      = ["CAM", "HTR_CAM"]
-ELEC     = ["OBC", "PCDU", "GPS", "UHF_TRX", "STX"]
+ELEC     = ["OBC", "PCDU", "GPS_1", "UHF_TRX", "STX"]
…
✔ dry-run: 6 files would change (nothing written)
```

ほかのものがまだ参照している部品の削除は、拒否されます。拒否の内容は削除によって生じる診断の一覧です（たとえば「Mount target part `CAM` is not defined」）。何も書き込まれません。参照しているファイルを先に削除するか付け替えるか、`fune part rename` を使ってください。

## モードとシーケンス

```console
$ fune mode table
 Part      NOMINAL           MISSION               DOWNLINK          SAFE
─────────────────────────────────────────────────────────────────────────────────────
 CAM       off               standby (on 50.0 %)   off               off
 EPT       off               off                   off               off
 GPS       on                on                    on                off
 HTR_BAT   off (on 20.0 %)   off (on 10.0 %)       off (on 10.0 %)   off (on 40.0 %)
 …
```

括弧の中の文字列はデューティで、別の状態にある時間の割合です。 日照中の状態が未指定でも、蝕中の割当があれば `not specified [eclipse=…]` と表示します。

| コマンド | 内容 |
|---|---|
| `fune mode add <ID> [--label …] [--from <MODE> \| --fill <STATE>]` | モードを追加します。`--from` は、別のモードの表をコピーします。`--fill off` は、種類にその状態がある部品すべてにその状態（時間割合なし）を入れます。種類にその状態がない部品は未指定のままです。どちらも付けないと、どの部品の行もないモードになります。モードに状態がない部品は数えられず（0 W とは扱いません）、`fune check` が 1 つずつ、設定するコマンド（`fune mode set <MODE> <PART> <STATE>`）をつけて警告します |
| `fune mode set <MODE> <PART> <STATE> [--duty state=fraction] [--active N] [--spare-state S]` | モードの中の部品の状態を設定します。`--duty tx=0.1` は、時間の 10 % を `tx` で過ごすという意味です |
| `fune mode unset <MODE> <PART>` | モードから部品の行を削除します |
| `fune mode duration <MODE> --max-duration "90 min"` | 最大継続時間を書きます（フラグを省くと削除します） |
| `fune mode timing <MODE> --when sunlit` | 最長継続時間の評価でそのモードを使う時機を書きます。別の形は `--start eclipse_exit --offset "5 min"` です |
| `fune mode move`, `rename`, `rm` | 並べ替え、名前の変更、削除。ケース、シーケンス、フェーズがまだ使っているモードの削除は拒否され、メッセージにそれらが挙がります |
| `fune mode view <SYSTEM>` | `power`、`cdh`、`thermal`、`aocs` のモードごとの値を、日照と蝕に分けて表示します |

例: ダウンリンク中はカメラをスタンバイにします（ドライラン）。

```console
$ fune mode set DOWNLINK CAM standby --dry-run
--- a/modes/DOWNLINK.toml
+++ b/modes/DOWNLINK.toml
@@ -3,7 +3,7 @@
 max_duration = { value = 15.0, unit = "min" }

 [states]
-CAM     = { state = "off" }
+CAM     = { state = "standby" }
```

`fune mode view power` は各モードでの各部品の消費電力を表示します。GUI の「電源」ページが表示する表です。

```console
$ fune mode view power
Sunlit
 Part                            NOMINAL    MISSION    DOWNLINK   SAFE
───────────────────────────────────────────────────────────────────────────
 CAM                                  0 W     4.20 W        0 W        0 W
 EPT                                  0 W        0 W        0 W        0 W
 GPS                               900 mW     900 mW     900 mW        0 W
 …
```

`fune mode view aocs` は、表示した解析のどれかに入力不足、実行失敗、または違反があれば終了コード 1 を返します。表と `--json` で終了コードは同じです。例えば、デモのコピーで `fune unset analysis.aocs.law.SAFE` を実行すると、`SAFE` のリアクションホイールとセンサ視野の欄に `missing inputs` と表示され、終了コードが 0 から 1 に変わります。 色を無効にしていても、違反は `violation` と表示されます。

姿勢系の表示では、機体の軸方向と対角方向のサンプルのうち、最も遅い RCS アンロード時間を使います。MTQ の有効双極子が 0 のときは MTQ の時間が空になり、RCS の評価は続けます。表には解析の状態が出て、アンロード時間は `--json` の出力の `unload_times` で確かめます。RCS の 1 日分の噴射時間に違反がある場合も、終了コードは 1 になります。カードのアンロード時間は、そのモードで使う機器で評価します（軌道条件は既定ケースのものを共有します）。`fune mode view cdh` では、書かれているのに読めないデータレート（たとえば未知の単位）の部品と合計は値なしになり（その行に警告の記号は出ず、原因は不足入力の表に出ます）、入力不足としても返すので、終了コードは 1 になります。これはモードの有無によりません。モードが 1 つもない設計では表示する値はありませんが、読めないデータレートがあれば不足入力として報告し、終了コードは 1 になります（なければ 0 です）。`fune mode view aocs` も、モードがない設計では、`aocs.rw_unloading`・`aocs.unload_time`・`aocs.sensor_fov` が使う値のうち書かれているのに読めないもの、軸がゼロか、範囲を走査できない可動の関節、軌道に当てられない既定ケースの値を、同じように報告します。書かれていないだけの値は報告しません。

`fune mode view power --analyzed` は、モードごとの電力バジェットと、電池の値の不一致など電力収支全体の判定を表示します。全体の判定は **Power balance checks** に載ります（JSON では、判定があるときに最上位の `checks` に載ります）。警告だけならコマンドは成功します。解析付きの表示で存在しない `--case <ID>` を指定すると、設計書の書き出しと同じく `not_found` を返し、終了コードは 2 になります。電力収支は、最長継続時間が解析期間に収まらないときは DoD とエネルギー収支を警告にします。

`fune mode view power` と `fune mode view thermal` では、書かれているのに読めない消費電力（たとえば未知の単位）の部品は値なしで表に残り、合計も値なしになります。その部品は入力不足として報告されるので、終了コードは 1 になります。熱では、読めない `heat_fraction` と、`heat_fraction` を書いていないときの読めない `rf_output` も同じ扱いです（`heat_fraction` を書いてあればそれを優先し、`rf_output` は使いません）。

並びに解析刻みより短い区間があるとき、`fune analyze power.energy_balance` は `sequence_resolution` を出します。

シーケンスは継続時間つきのモードを順に並べたものです。電力の解析は使用中のシーケンスをシミュレーションします。`fune sequence ls` は一覧を表示し、`fune sequence set` は 1 つを丸ごと書き、`fune sequence rm` は 1 つを削除します。

```console
$ fune sequence ls
 Name       In use   Anchor                    Segments
───────────────────────────────────────────────────────────────────────────────────────────────────────────────
 default    yes                                NOMINAL 76.0 min, MISSION 5.00 min, NOMINAL 5.00 min, DOWNLINK 9.60 min
 downlink            eclipse_exit + 10.0 min   NOMINAL 60.0 min, DOWNLINK 15.0 min, NOMINAL 20.6 min
 imaging             eclipse_exit              NOMINAL 40.0 min, MISSION 10.0 min, NOMINAL 35.6 min, DOWNLINK 10.0 min
$ fune sequence set imaging_day --segments "NOMINAL=76 min,MISSION=5 min" --anchor eclipse_exit --dry-run
--- a/analysis/power.toml
+++ b/analysis/power.toml
@@ -57,3 +57,14 @@
…
+[sequences.imaging_day]
+anchor = { from = "eclipse_exit" }
…
```

シーケンスを使用中にするには、`fune setting set analysis.power.active_sequence imaging_day` を実行します。

## ケース、フェーズ、形態

軌道と環境の設定は `fune set conditions.<…>` で書きます。[最初の衛星のチュートリアル](first-satellite.md#11-解析を実行して不足している入力を埋める)を参照してください。

ケースは`fune case set <ID>` で作ります。すでにあるケースにはレコード全体を置き換えます。指定しなかったフィールドは削除され、コマンドがそれを一覧で表示します。1 つのフィールドだけを変えるには、`fune set cases.<ID>.<field>` を使います。

```console
$ fune case ls
 ID              Name                          Modes     Phase         File
────────────────────────────────────────────────────────────────────────────────────────
 cold_safe       Cold (safe mode)              SAFE      NOMINAL_OPS   cases/cold_safe.toml
 eclipse_worst   Worst-case eclipse (β = 0°)   NOMINAL   NOMINAL_OPS   cases/eclipse_worst.toml
 hot_imaging     Hot (imaging)                 MISSION   NOMINAL_OPS   cases/hot_imaging.toml
$ fune case set my_case --mode NOMINAL --label "My case" --dry-run
--- a/cases/my_case.toml
+++ b/cases/my_case.toml
@@ -0,0 +1,2 @@
+label = "My case"
+mode  = "NOMINAL"
✔ dry-run: 1 files would change (nothing written)
```

ケースのフィールドは`--label`、`--description`、`--mode`、`--phase`、`--side nominal|min|max`、`--thermal-case`、`--beta "60 deg"`、`--orbits`、`--sun-distance "0.7 AU"`、`--epoch <ISO 8601>` です。ほかのケースのコマンドは`rename`、`rm`、`set-phase`、`unset-phase`、`set-epoch`、`unset-epoch` と、軌道の最悪の日からケースを作る `from-eclipse`、`from-sun-distance`、`from-geometry` です。

`case from-geometry` と `maneuver set-window` は、計算に使ったリビジョンを適用時に照合します。計算の間に設計が変わると、終了コード 3 で競合を報告します。

まだ参照されているケースの削除は拒否され、メッセージが何が参照しているかを示します。

```console
$ fune case rm hot_imaging
✖ Invalid input: Analysis case `hot_imaging` cannot be removed: referred to by `default_case` in analysis/common.toml; `quantify.cases` of requirement(s) R_STORAGE. Change those first
```

フェーズ、モード、形態、出典、リンク、地上局、カタログの項目も同じです。拒否のメッセージはそれを参照しているファイルやエンティティを挙げるので、先に何を変えればよいかが分かります。

フェーズの一覧です。

```console
$ fune phase ls
 #   ID            Name                          Duration   Configuration   Modes                           Orbit      Law   Cases
─────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
 1   LEOP          Launch and early operations     30.0 d   STOWED          SAFE NOMINAL
 2   NOMINAL_OPS   Nominal operations               730 d                   NOMINAL MISSION DOWNLINK SAFE                    cold_safe eclipse_worst hot_imaging
 3   DISPOSAL      Disposal                         180 d                   SAFE NOMINAL                    override
```

`fune phase add|set|rm|rename` は見出しのフィールドを書きます。`phase add|set` は `--field PATH=VALUE`（繰り返せます。`PATH` と `VALUE` は `set-field` に渡すものと同じで、たとえば `--field orbit.altitude="550 km" --field law.NOMINAL.law=nadir_pointing`）と `--orbit` も取り、見出しと上書きを 1 回の編集で書きます。`orbit.*` のフィールドが 1 つでもあれば（`--orbit` は、`orbit.*` が無いとき空の上書きにします）軌道の上書きを丸ごと置き換え、`law.*` のフィールドが 1 つでもあれば姿勢則の上書きを丸ごと置き換えます。どちらも書かなければ、`set` は今の上書きを残します。GUI の「CLI としてコピー」もこの形なので、貼ったコマンドは 1 回の編集で、途中で止まることはありません。上書きは 1 値ずつ `set-field`、`unset-field`、`copy-orbit`、`unset-orbit`、`unset-law` で書きます（`unset-law <ID>` のようにモードを省くと、全モードの上書きを消します）。`fune phase show <ID>` は 1 つのフェーズを表示します。 `phase ls` と `phase show` には、フェーズに形態を設定していれば、その ID が表示されます。`fune phase rm NOMINAL_OPS` は、ケースがそのフェーズを参照している間は拒否されます。

**軌道ビューアのデータ。** `fune orbit view` は、軌道ビューアが描くものをフェーズごと（フェーズが無い設計は設計の軌道）に表示します。軌道の種類、中心天体、期間、周期、高度の範囲、取ったサンプルの数、サンプルした 1 周の中の蝕の区間の数、中心天体で意味のある見方（`space`、地球と月の軌道なら `ground_track`、日心の軌道なら `ecliptic`）です。表の下に、出せる**回転座標系**、日付つきの遷移のマヌーバと通過の印、地上局を並べます。回転座標系は、2 つの天体（主天体とその副天体）と一緒に回る座標系です。原点は区間の中心天体、+x は主天体から副天体へ向かい、z は 2 天体の公転の角運動量の向き、y は右手系になるよう決め、位置はメートルのままです。出す規則は次のとおりです。親のある天体のまわりの区間（太陽のまわりの地球、地球のまわりの月の軌道、太陽のまわりの惑星）には、親と天体の座標系（太陽–地球 回転座標系では太陽が −x）を出します。地球のまわりで、軌道が月の平均距離の半分以上まで届く区間には、地球–月の座標系（月が +x）も出します。太陽のまわりの区間には出しません。一覧には、座標系の名前、原点、+x の向き、その座標系で描く区間を示します。「one period only」の付いた区間は、周期的な軌道を 1 周期だけサンプルしたものです。`--json` はビュー全体を出し、`GET /orbit/view` と同じ JSON です。サンプルした位置はメートル、地上軌跡は度で日付変更線で分け（点ごとの時刻も、サンプルした位置と同じ軸で入ります）、蝕の区間、印、描く天体、地上局、地球の海岸線（`coastline`。描くためだけの、度の折れ線。`coastline_unit_sphere` は、同じ点を地球固定座標の軸の半径 1 の球面に置いたもの。地球の地上軌跡を持つフェーズが無ければ空）、`rotating_frames` が入ります（座標系ごとに、区間のサンプルと同じ添字の回転座標系での位置、印の位置、区間の期間にわたる原点・組のもう一方の天体の位置と、表示する期間の最初の日から 1 周分の、原点のまわりを回る天体の位置です。座標系の中の各フェーズは、そのフェーズの期間の天体の位置も `companions` に持ちます）。各フェーズには `maneuvers` も入ります。フェーズが軌道を取るマヌーバの名前と、マヌーバ解析の ΔV です。どのフェーズも使っていない日付のないマヌーバは図に位置を持たないので、表の下と `undated_maneuvers` に挙げます。軌道を作れないフェーズは、足りない入力とともに一覧に出ます。 サンプルがあっても不足入力が残るフェーズは、軌道のないフェーズ（`no orbit:`）と同じように、表の下に理由を出します（`missing inputs:`）。高度と距離の範囲は、サンプルの間も含めた、取った期間の全体の値です。何周もする軌道ではサンプルを増やします。周回が多く、ふつうより間隔を広げるときは、隣り合うサンプルの間の角を添えてそのフェーズを挙げます（`coarse samples:`。JSON では `path.coarse_turn`）。

地上局ごとの可視の表には、フェーズの表示期間内の可視区間の数と可視時間の合計が出ます。遠方の軌道があれば、表示期間内の地球からの距離と片道の光の伝搬時間の範囲、太陽が地球を隠す時間も表に出ます。`--json` の `readouts` は軌道サンプルと同じ添字の日時（UTC）と、遠方の軌道における整形済みの太陽距離、地球距離、光の伝搬時間、地球距離と光の伝搬時間の範囲（`earth_range`・`light_time_range`）です。太陽のまわりのフェーズには `earth_sight` があり、`hidden` は地球の中心が太陽の向こうに隠れる区間です。地球のフェーズでは `earth_overlay` に自転角 [rad]、局ごとの可視区間（開始・終了の時刻と最大仰角）、最低仰角ごとの可視範囲（角半径と日付変更線で分けた地図の折れ線）が入ります。局の地球固定座標は `position_ecef_m` です。

```console
$ fune orbit view
 #   Phase                                Kind    Central   Start                  Duration   Period     Altitude   Samples   Eclipses   Views
─────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
 1   Launch and early operations (LEOP)   orbit   Earth     2027-04-01T00:00:00Z     30.0 d   95.6 min     550 km       181          4   space ground_track
 …
Rotating frames
 Frame                      Origin   +x points           Phases
──────────────────────────────────────────────────────────────────────────────────
 Sun–Earth rotating frame   earth    from sun to earth   Launch and early operations (LEOP) (one period only), …
```

形態（configuration）は収納状態や展開状態のような、部品の姿勢に名前を付けた重ね合わせです。`fune configuration ls` は形態の一覧と、それぞれが動かす部品を表示します。`add`、`set`、`rm`、`rename`、`unset-pose` で編集します。姿勢は `fune part place <PART> --configuration <ID>` で書きます。

```console
$ fune configuration ls
 ID       Name     Overridden parts
────────────────────────────────────
 STOWED   Stowed   SAP_PY
$ fune configuration show STOWED
Stowed (STOWED)
  description  Launch configuration: the deployable paddle SAP_PY is folded flat onto the +X face …
  overridden   SAP_PY
  file         configurations/STOWED.toml
```

## 要求

`fune requirement add <ID>` には、記述、量（次元: `Mass`、`Power`、`Temperature` など）、向き（`--kind at_most|at_least|equal|range`）、境界値が必要です。確認するものは`--budget mass|power|data` か、`--analysis <ID>` と `--check <key>` の組です。

```console
$ fune requirement add R_TEST --statement "Test" --quantity Mass --kind at_most --value "7 kg" --budget mass --dry-run
--- a/requirements/R_TEST.toml
+++ b/requirements/R_TEST.toml
@@ -0,0 +1,9 @@
+statement = "Test"
+quantity  = "Mass"
+
+[constraint]
+kind  = "at_most"
+value = { value = 7.0, unit = "kg" }
+
+[verify]
+budget = "mass"
✔ dry-run: 1 files would change (nothing written)
requirement.source_missing

  ⚠ A requirement should name its source (a source ID in sources/)
```

末尾の警告は `--source <ID>` を求めています。そのほかのオプションは`--statement-en`、`--label`、`--tolerance`、`--min`/`--max`（範囲）、`--value-from`/`--tolerance-from`/`--min-from`/`--max-from`（その量の出典を `'{"source":"lv_icd","at":"p.4"}'` のような JSON オブジェクトで渡します。キーは `source`、`at`、`note`）、`--all-cases true|false`、`--cases a,b`、`--derives-from R_A,R_B`（上位の要求）、`--input mission_duration` です。`fune requirement set` は要求全体を置き換えます。`fune requirement rm` は要求を削除します。

適合表は判定を集めたものです。違反があると、終了コード 1 で終わります。要求のファイルが読めないときも同じで、その要求を未検証の行として残し、ファイル名と行を示します（ほかの要求は、これまでどおり判定します）。ただし、読めない要求の上限や値を計算に使う解析とバジェットの要求は、同じく未検証とします（`comm.data_throughput` は、要求された回線余裕を使います）。集計対象の部品（電力では集計したモードの部品）が未計上の場合、推薬の入力が不足している場合、または推薬解析が失敗した場合は、違反が確認されていないケースを未検証とし、理由を示します。書かれているのに読めない消費電力、質量、データレートの部品があると、そのバジェットの合計は出ません。このときは、読める値だけで上限を超えていれば違反、超えていなければ未検証です。部品の一部の状態の単位だけが読めないときは、その部品の読める状態の値を時間割合を掛けてこの判定に使い、読めない状態は 0 として数えます。状態の値の形が誤っているとき（`value.syntax`）は、その値のどの状態も数えません。`budget/allocation.toml` の行が読めなくても（次元の違う単位など）、要求の上限との比較は止めず、判定に（未検証のケースではその理由に）その行の誤りを添えて示します。読めない値があって合計が出ないときも同じです（`fune budget` そのものは、行を直すまで失敗します）。

```console
$ fune requirement compliance
 Verdict          ID               Requirement                                                   Constraint   Cases        Detail
 ✔                R_BAT_TEMP       The battery shall stay above 0 degC in every analysis case.      ≥ 0 °C   cold_safe, eclipse_worst, hot_imaging   cold_safe · BAT minimum temperature …
 ? not verified   R_DEPLOY         The antenna shall be deployed within 30 minutes after separation.   ≤ 30.0 min   default   no analysis check or budget linked
 …
 ✖                R_STORAGE        The data held on board shall not exceed the OBC storage of 8 GB.   ≤ 8.00 GB   eclipse_worst, hot_imaging   hot_imaging: Total 108 GB against limit 8.00 GB
17 requirements: 13 ok, 0 warning, 1 violation, 3 not verified
```

列はここでは省略しています。読むべきなのは最後の行です。

`--deny-unverified` を付けると、未検証の要求があるときにも終了コード 1 で終わります。`--run-tools` を付けると、要求が指す[自分の解析](custom-analyses.md#要求を確かめるのに使う)のコードを動かします。付けなければ、残っている結果だけを使います。

## 通信リンクと地上局

地上局は `conditions/ground/` にあるファイルです。`fune ground add` は位置を書きます（`--latitude`、`--longitude`、`--altitude`、`--min-elevation`）。電波の帯域ごとの性能は `fune set conditions.ground.<ID>.link.<band>.<field>` で書きます。-90 から 90 deg の外の緯度や、0 から 90 deg の外の最小仰角は拒否されます。

```console
$ fune ground add TEST_GS --latitude "35.7 deg" --longitude "139.7 deg" --dry-run
--- a/conditions/ground/TEST_GS.toml
+++ b/conditions/ground/TEST_GS.toml
@@ -0,0 +1,2 @@
+latitude  = { value = 35.7, unit = "deg" }
+longitude = { value = 139.7, unit = "deg" }
$ fune ground add BAD --latitude "95 deg" --longitude "139.7 deg" --dry-run
✖ Nothing was written because of validation errors (1)
setting.range

  × Latitude must be from -90 to 90 deg
  help: parameter: conditions.ground.BAD.latitude  conditions/ground/BAD.toml:1
```

リンクは `analysis/comm.toml` のセクションで、送受信機の部品と地上局の帯域を結びます。`fune link add <ID>` はリンクが読み込まれるために必要なフィールドを書きます。損失と変調方式は `fune set analysis.comm.link.<name>.<field>` で設定します。

```console
$ fune link add x_down --direction down --part STX --band s_band --dry-run
--- a/analysis/comm.toml
+++ b/analysis/comm.toml
@@ -35,3 +35,8 @@
…
+[link.x_down]
+direction = "down"
+part      = "STX"
+band      = "s_band"
$ fune set analysis.comm.link.s_down.pointing_loss "1.5 dB" --dry-run
…
-pointing_loss       = { value = 1.0, unit = "dB" }
+pointing_loss       = { value = 1.5, unit = "dB" }
```

回線ごとのデータレートは追加時に指定でき、後から変更や解除もできます。解除すると回線の向きに応じた送受信機のレートに戻ります。

```console
$ fune link add x_down --direction down --part STX --band s_band --data-rate "64 kbit/s"
$ fune set analysis.comm.link.x_down.data_rate "128 kbit/s"
$ fune unset analysis.comm.link.x_down.data_rate
```

`fune set analysis.comm.band.s_band.label "S band"` で帯域に表示名を付けます。
`fune setting ls` では、その帯域を使う回線に表示名が出ます。`--band` には帯域 ID を渡します。
`fune report export` の回線バジェットの表では、帯域の表示名と周波数が出ます。

`fune ground rename|rm` と `fune link rename|rm` は、参照（解析が使う地上局の一覧、ダウンリンクの選択、要求のチェック）を整合させます。要求のチェックが参照しているリンクや地上局の削除は、拒否されます。

```console
$ fune link rm s_down
✖ Invalid input: Link `s_down` cannot be deleted: `verify.check` of requirement(s) R_LINK_S, R_PFD refers to it. Update or remove those requirements first
```

解析が使う地上局は、一覧 `analysis.comm.stations` です。

## マヌーバ

マヌーバは `maneuvers/` にあるファイルで、実行順に並びます。マヌーバには区分（`insertion`、`station_keeping`、`unloading`、`deorbit`、`other`）と方式（`impulsive`、`finite_burn`、`low_thrust`、`propagated`）が必要です。

```console
$ fune maneuver ls
 #   ID        Name                                Category    Method       Thruster   Target
───────────────────────────────────────────────────────────────────────────────────────────────────────
 1   RAISE     Orbit raise 550 → 600 km            Insertion   Low thrust   EPT        altitude 600 km
 2   DEORBIT   Deorbit (lower perigee to 250 km)   Deorbit     Impulsive    EPT        perigee_altitude 250 km
$ fune maneuver add TCM --category station_keeping --method impulsive --delta-v "15 m/s" --dry-run
--- a/maneuvers/TCM.toml
+++ b/maneuvers/TCM.toml
@@ -0,0 +1,3 @@
+category = "station_keeping"
+method   = "impulsive"
+delta_v  = { value = 15.0, unit = "m/s" }
```

`--delta-v` で `impulsive` と `low_thrust` のマヌーバに ΔV の余裕を直接指定できます。`finite_burn` または `propagated` と組み合わせると、`fune check` と `fune analyze propulsion.maneuvers` の両方でエラーになります。

`fune analyze propulsion.maneuvers` では、目標の省略した要素を直前のマヌーバが実際に到達した軌道から取ります。`propagated` のマヌーバは直前のマヌーバの終了時刻に始まります。衛星が出発の噴射を行う日付つきの遷移では、出発の赤緯の絶対値がパーキング軌道面の上限を超えると警告します。上限は傾斜角とその補角の小さい方です。

`--thruster`、`--after`、`--altitude`、`--perigee-altitude`、`--apogee-altitude`、`--inclination`、`--body` は目標を記述します。`fune maneuver set` はマヌーバを置き換え（値と単位が変わらない量の出典は残ります）、`rm` は削除し（あとのマヌーバは、その前のマヌーバにつなぎ直されます）、`rename` は名前を変え、`set-window` は日付探索の結果から、天体間の遷移の日付を書きます。

## ほかの道具で設計した軌道

`fune table import` は、CCSDS OEM のファイル（文字の形式の KVN）を `tables/` の状態の表に変換します。そのあと、表を軌道として選びます。

```sh
fune table import CRUISE cruise.oem
fune set conditions.orbit.table CRUISE
fune set conditions.orbit.source table
```

ファイルに区間が複数あれば、`--segment 2` のように 1 つ選びます。`--replace` は新しいファイルで同じ表を置き換え、`--label` は表示名を決めます。書式と、取り込めないものは[設計モデル](../../model.md#713-tables-tables-of-states)にあります。

## ネット、ハーネス、定義、図の配置

これらのコマンドは使う機会が少なめです。編集はどれも `--dry-run` を受け付けます。

ネットは電気的な接続です。ネットには種類（`power`、`data`、`rf`）と、レール電圧などの任意のフィールドがあります。

`--regulated false` は、公称のレール電圧はあっても安定化されていない電圧をそのまま配る出力に付けます。`--note "<文>"` は補足を書きます。どちらも `fune report export` の電源のチャンネルの表に出ます。

負のレール電圧は `--rail "-5 V"` のように指定できます。`net add`、`net replace`、`net set` では、`--source` と `--master` のポート参照の前後にある空白を取り除きます。

```console
$ fune net add P28V --kind power --rail "28 V" --limit "2 A" --dry-run
--- a/nets/P28V.toml
+++ b/nets/P28V.toml
@@ -0,0 +1,3 @@
+kind  = "power"
+rail  = { value = 28.0, unit = "V" }
+limit = { value = 2.0, unit = "A" }
✔ dry-run: 1 files would change (nothing written)
```

`fune net connect <PART>.<PORT> <NET>` はポートをネットに接続し、`disconnect` は外します。`fune net set` と `unset` はネットのフィールドを変え、`replace` はネットを書き直します。`rename` と `rm` は参照を整合させます。

ハーネスのセグメントは2 つのポートの間の物理的なケーブルです。`fune harness set` はセグメント全体を書きます（残したいフィールドはすべて指定します）。

```console
$ fune harness set H_TEST --from OBC.CAN1 --to GPS.DATA --nets CAN_BUS --length "0.2 m" --dry-run
--- a/harness/H_TEST.toml
+++ b/harness/H_TEST.toml
@@ -0,0 +1,4 @@
+from   = "OBC.CAN1"
+to     = "GPS.DATA"
+nets   = ["CAN_BUS"]
+length = { value = 0.2, unit = "m" }
✔ dry-run: 1 files would change (nothing written)
```

属性と種類の定義です。`fune attr add` は新しい属性を定義します（型、次元、使える単位、列挙なら記号、曲線（`--type curve`）なら引数の次元を `--at-dimension` で。`--min`、`--max`、`--default` は SI の有限の数で、`NaN` や無限大は上下限を黙って落とさずに拒みます）。`fune kind add` は部品の種類を定義します（状態、必須と任意の属性、ポートのひな型）。`--extends` を省くと `component`（共通の属性と比熱の既定値）を継承し、`--extends none` で何も継承しない種類（機器でない種類など）になります。どちらにも `ls`、`replace`、`rename`、`rm` があります。組み込みの定義は置き換えられません。

```console
$ fune attr add wheel_count --type scalar --dimension Dimensionless --label "Wheel count" --dry-run
--- a/defs/attribute/wheel_count.toml
+++ b/defs/attribute/wheel_count.toml
@@ -0,0 +1,3 @@
+label     = "Wheel count"
+type      = "scalar"
+dimension = "Dimensionless"
$ fune kind add cold_plate --extends component --states "off,on" --required "mass" --dry-run
--- a/defs/kind/cold_plate.toml
+++ b/defs/kind/cold_plate.toml
@@ -0,0 +1,4 @@
+label    = "cold_plate"
+extends  = "component"
+states   = ["off", "on"]
+required = ["mass"]
```

熱テーブルです。`fune thermal tables` は節点間の熱結合（使っている値とその出どころ）、外面のコーティング、節点ごとの最低・最高温度と判定を表示します。GUI の「結合と表面」タブが表示するものと同じです。読むだけです。編集は `fune set analysis.thermal.conductive.<A>.<B>`（および `radiative`、`coating`、`surface`）で行います。

```console
$ fune thermal tables
Couplings
 Kind         Node A     Node B     Value        Source
─────────────────────────────────────────────────────────────
 conductive   BAT        BUS        0.0500 W/K   Written value
 conductive   BAT        PANEL_MZ   0.0300 W/K   Written value
 conductive   BUS        ELEC         2.50 W/K   Mount default
 …
```

確認済みの指摘です。幾何の検査は部品の箱どうしの重なりと、プルームや視野が部品にかかることを警告します。指摘が箱モデルによる既知の見かけ上のものなら、理由をつけて確認済みにします。指摘は一覧に残りますが、警告はしなくなります。`fune acknowledged rm` は確認済みを取り下げます。

```console
$ fune acknowledged add interference SAP_PY SP_PY --reason "Hinge edge of the box model" --dry-run
--- a/analysis/structure.toml
+++ b/analysis/structure.toml
@@ -22,4 +22,4 @@
 finding = "interference"
 first   = "SAP_PY"
 second  = "SP_PY"
-reason  = "Hinge edge: the paddle box and the solar panel box meet at the hinge line, where the real parts only touch"
+reason  = "Hinge edge of the box model"
```

（デモではこの組はすでに確認済みなので、ドライランでは理由が置き換わります。）2 つの解析のうち片方が回らないとき（寸法が足りないときなど）は、その解析の指摘の確認済みを、比べる相手がないので古いとは知らせません。形態を指さない確認済みも、それが効く配置のどれかでその指摘の解析が回らなかったときは、所見がそこにだけあるかもしれないので古いとは知らせません。

図の配置です。GUI の「システム図」ページは節点を自動で配置します。`fune view set <DIAGRAM> <NODE> --pos X,Y` は節点を固定し（`--size W,H`、または `--width` か `--height` だけで大きさも固定します）、`fune view edge-set` は線の経路を固定し、`fune view ls <DIAGRAM>` は固定したものを一覧にし、`fune view reset <DIAGRAM>` は自動配置に戻します。配置は `view/` に保存されます。部品やネットを消す（`fune part rm`、`fune net rm`）と、その節点と通る線が配置から外れ、名前を変える（`fune part rename`、`fune net rename`）と、節点と線のキーが書き換わるので、名前を変えたカードは位置と経路を保ちます。GUI で節点をドラッグしたときも、同じものが書かれます。

```console
$ fune view set electrical RW_X --pos 420,120 --dry-run
--- a/view/electrical.toml
+++ b/view/electrical.toml
@@ -0,0 +1,2 @@
+[nodes]
+RW_X = { x = 420, y = 120 }
✔ dry-run: 1 files would change (nothing written)
```

プロジェクトの設定です。`fune project set name <NAME>` と `fune project set label <TEXT>` は、`fune.toml` の `[project]` テーブルを書きます。`fune project unset label` はラベルを削除します。

## 解析とバジェットを実行する

`fune analyze ls` はすべての解析を領域、ID、名前、種類つきで一覧にします。`fune analyze <ID>` は 1 つを実行します。解析は[解析のページ](../analyses/index.md)で説明しています。

```console
$ fune analyze ls
 Area         ID                            Name                                           Kind          Input
───────────────────────────────────────────────────────────────────────────────────────────────────────────────────
 aocs         aocs.rw_unloading             RW unloading frequency                         time series   built from design
 aocs         aocs.unload_time              Momentum unloading time                        steady        built from design
 …
$ fune analyze comm.link_budget
✔ comm.link_budget ran
     KPI                 Value
─────────────────────────────────
 ✔   Link margin (min)   3.05 dB
 Verdict   Target   Item                                 Detail
─────────────────────────────────────────────────────────────────────────────────────────────────────
 ✔ ok               s_down@TOKYO_GS link margin          Margin 5.95 dB (required at least 3.00 dB)
 …
Use --json for the full result
```

| オプション | 意味 |
|---|---|
| `--case <ID>` | 解析ケースを指定して実行します |
| `--configuration <ID>` | 形態（姿勢）から入力を組み立てます |
| `--ops <FILE>` | 保存していない編集（Op の JSON ファイル、標準入力なら `-`）をメモリ上で適用してから解析します。何も書き込みません |
| `--input <FILE>` | 入力全体を与える JSON ファイル。設計から組み立てません（解析自身の入力の型が知らない欄は誤りです。書き間違えたキーを黙って無視しません。例外は `sat-astro` の共有の部品です。軌道の指定（`central`、`beta` など）とベクトル `{x, y, z}` のキーは検査しないので、`unit` などほかのキーは無視され、成分は SI として読まれます。綴りは解析のページで確かめてください） |
| `--approve` | 自分で書いた解析 `tools.<ID>` で使います。今のコードを許可してから動かします |
| `--rerun` | 自分で書いた解析で使います。同じ入力の結果が残っていても、コードを動かし直します |
| `--detail` | 重い任意の出力も返します（`--json` で） |
| `--json` | 完全な結果: KPI、チェック、入力、出力、時系列、不足している入力 |

入力が不足しているとき、実行が失敗したとき、チェックが違反のときは、終了コードが 1 になります。入力が不足していると、コマンドは不足している入力を理由つきで 1 つずつ挙げ、それを直す `fune set` コマンドを示します（[チュートリアルのステップ 11](first-satellite.md#11-解析を実行して不足している入力を埋める)）。

`fune analyze tools.<ID>` は、自分で書いた解析を動かします。先に `fune tool approve <ID>` でコードを許可しておきます（[自分の解析を書く](custom-analyses.md)）。

`fune analyze structure.interference` では、関節の走査で幾何の変位の上限を報告します。近くのサンプルが縁の接触に分類される場合は、サンプルの間の重なりを見落とすことがあります。

`fune analyze structure.launch_fit` は、測った包絡に入っていない部品があれば `envelope_incomplete` の検査を出します。寸法が書いてあるのに使えない部品があれば警告になり、寸法の無い部品だけなら判定は変わりません。この警告だけなら終了コードは 0 です。`structure.static_load` は、モーメント許容値がある接点で横荷重に必要な腕（`cg_height`。0 と分かっていれば 0 を指定できます）が欠けていれば失敗します。`structure.modal_fem` は、傾いたパネルの格子間隔が併合許容差以下の場合、またはタブの辺に節点が見つからない場合に失敗します。解析に失敗したときの終了コードは表と JSON のどちらも 1 です。

`fune analyze orbit.decay` では、宇宙天気の表が導入されていれば、有効な元期から軌道寿命の積分期間と軌道維持期間の長いほうまで日付別の列を作ります。列は一定の間隔でサンプルし、各サンプルは次のサンプルまで保たれるので、表の範囲がサンプルの間で終わるときは、次のサンプルまで表の値を使います。表の範囲を超えた日付の最初のサンプルから、表の値ではなく既定の中程度のプリセットを使い、いつからそうなるかは出力の `weather_sources` のサンプルの時刻で分かります。この列を使った解析では表の版を表示し、JSON では `space_weather` に含めます。`--input` を使う場合は、渡した入力の `dated_weather` に従います。

バジェットは`fune budget mass|power|data` で表示します。`--case` を付けると、電力とデータをそのケースのモードだけで数えます。`--ops` は保存していない編集を適用します。配分のない行には判定がありません（欄は空白、JSON では `"verdict": null`）。上限のない合計にも判定の印は付きません。データバジェットは保持量と保持期間を示します。質量バジェットは、ハーネスの暫定見積もりと記録したハーネスの質量の大きいほうを、別の行に示します。質量が分からないハーネスは一覧に出します。

配分の単位を換算できない場合や、次元が合わない場合は、入力エラーです（終了コード 2）。推薬の入力不足や推薬解析の失敗があると、質量バジェットは表でも JSON でも終了コード 1 になります。

```console
$ fune budget power
Power budget
power.mode_load  mode DOWNLINK
     Row             Current   With growth   Allocated   Margin
─────────────────────────────────────────────────────────────────
 ✔   AOCS             4.32 W        4.58 W      6.00 W    1.42 W
 …
 ✖   Communication    10.3 W        11.3 W      3.00 W   -8.27 W
 …
✔ Total 18.7 W  limit 24.0 W (system margin 15.0 %)  margin 1.68 W
```

書き込まずに仮定を試すには、変更を JSON の Op で記述して、結果を見ます。

```console
$ cat ops.json
[{"op":"set_value","part":"CAM","attr":"mass","value":{"type":"scalar","data":{"value":1.2,"unit":"kg"}}}]
$ fune budget mass --ops ops.json | grep -i total
✔ Dry total 6.86 kg  limit 12.0 kg (system margin 10.0 %)  margin 3.94 kg
✔ Total with propellant 6.93 kg  margin 3.87 kg  (propellant from propulsion.propellant)
```

ファイルは変わりません。GUI は保存していない下書きに同じ仕組みを使っています。

## Op JSON を適用する

`fune apply <FILE>` はOp のファイルを適用します（標準入力は `-`）。GUI が送るのと同じ JSON で、多くの編集をまとめて行うスクリプトに向いています。

```console
$ fune apply ops.json --dry-run
--- a/parts/payload/CAM.toml
+++ b/parts/payload/CAM.toml
@@ -8,6 +8,9 @@
 [pose]
 position = { x = 0.0, y = -60.0, z = -90.0, unit = "mm" }

+[attr]
+mass = { value = 1.2, unit = "kg" }
+
 [ports.PWR]
 net = "P5V"

✔ dry-run: 1 files would change (nothing written)
```

Op の名前は `Create*`、`Remove*`、`Replace*`、`Set*`、`Unset*`、`Rename*` です（[docs/ja/architecture.md](../architecture.md) の 4.1 を参照）。前の名前（`add_catalog_source`、`add_local_catalog`、`update_attribute`、`update_kind`、`update_net`、`delete_attribute`、`delete_kind`）で書いたファイルも、今までどおり受け付けて同じ結果になります。

## 検査、整形、取り消し

```bash
fune check                   # exit 1 on an error
fune check --deny-warnings   # warnings fail too
fune fmt --check             # list files not in canonical form; exit 1 if any
fune fmt                     # rewrite them
```

部品やカタログ品の属性の形が誤っている（`value.syntax`。必須のキーがない、使えないキーがある）とき、`fune check` は誤りを出し、その属性を書かれていないものとしては扱いません。その属性を必要とする解析と、質量・電力・データのバジェットは、`<部品>.<属性>` を入力不足として示し、終了コード 1 で終わります。既定値やカタログの値を使ったり、その部品を除いたりして計算を続けることはありません。その属性を使わない解析とバジェットには影響しません（たとえばデータのバジェットは `storage_capacity` を使いません）。任意の入力だけがその属性を使うときは、その入力なしで解析を続け、使わなかったことを示します。`structure.launch_fit` は有限要素の見積もりや寸法が読めない部品を、推進系の解析はホイールのアンロードを、数値伝播はその値が要る力を外します。

設定のファイル（`conditions/`、`analysis/`、`budget/` の下）が読めないとき（`toml.syntax`、または `toml.schema`。つづりを誤ったキーや、新しい版の `fune` で加わったキーがある、など）も、ファイルがないものとしては扱いません。そのファイルを使う解析、バジェット、モード表示は、`analysis.power` のような 1 件の入力不足として、ファイル名と行を示し、終了コード 1 で終わります。既定値で計算を続けることはありません。そのファイルを使わない解析には影響しません。上に挙げた任意の入力は、同じように外します。ファイルがないだけなら、既定値を使います。

部品、カタログ品、種別、モード、マヌーバ、フェーズ、ケース、形態のファイルと `fune.toml` も同じです。ファイルが読めない部品を、何も知らせずに外すことはありません。バジェットは合計を出さず、その部品を使う解析は、ファイルを入力不足として示し（`STX: parts/comm/STX.toml, line 1: the file cannot be read, …`）、終了コード 1 で終わります。カタログ品や種別が読めない部品も同じです。一部の種類の部品だけを読む解析は、読めない部品がその種類かもしれないときだけ止まります（読めないファイルからも、`kind` と `catalog` は、分かるかぎり拾います。構文の誤りがあると拾えないので、どの種類でもありうるとみなします）。[適合表](#要求)では、すべてのケースで確かめる要求に、読めないケースを「確かめられない」として並べます。`fune.toml` が読めなければ、どの解析もバジェットも結果を出しません。要求のファイルが読めないときは、その要求から上限や入力を取るはずだった解析とバジェットが止まります（`verify` と `input` は、分かるかぎり拾います。構文の誤りがあると拾えないので、要求から上限を取る解析とバジェットはすべて止まります）。その要求は、適合表に未検証の行として残ります。

`fune fmt` はファイルを正規の形にします。キーの順序が固定され、`=` がそろい、TOML 1.0 になります。`fune` が書くファイルはすでに正規の形なので、`fmt --check` が報告するのは、手で編集したファイルだけです。`fune fmt` は Op ではないので、`fune undo` では取り消せません。

### 取り消しと履歴

```console
$ fune history
   1          fune set CAM.mass "1.2 kg" --source em_test_2026_10 --note "Heavier lens barrel"  1 file(s)
(keeps the last 100 edits; `fune undo` / `fune redo` move along this list)
$ fune undo
  modified parts/payload/CAM.toml
✔ Undid: fune set CAM.mass "1.2 kg" --source em_test_2026_10 --note "Heavier lens barrel"  rev b3:5e54b14f210a
```

`fune history` は編集を古い順に一覧にします。`fune undo` は直前の編集が変えたファイルを元に戻します。`fune redo` は取り消した編集をもう一度適用します。新しい編集をすると、やり直しの側は消えます。そのあとでエディタ、git、`fune fmt`、カタログの取得でファイルが変わっていると、取り消しは拒否されます（終了コード 3）。履歴は GUI と共有されます。GUI では「変更履歴」のポップオーバーに「元に戻す」と「やり直す」のボタンがあります。

**履歴に残るのは、最新の 100 件の編集までです。** 新しい編集を書くたびに古いものから消えるので、100 を超える `fune` コマンドのスクリプトは、最初まで取り消せません（最初の編集は一覧から消えています）。この上限はプログラムに固定されていて、プロジェクトの設定にはありません。長い構築スクリプトでは、編集を 1 つの Op ファイルにまとめて [`fune apply`](#op-json-を適用する) で適用してください。ファイル全体が 1 件の履歴になり、`fune undo` 1 回で全部を元に戻せます。`fune apply --dry-run` で先に結果を確かめられます。履歴の範囲を超えて前の状態に戻すには git を使います（長いスクリプトの前にコミットします）。

## 設計文書を書き出す

`fune report export` は自分の Typst 文書に使う設計報告書の表と図を書き出します。設計は何も変えません。

```console
$ fune report export --out exports/report
✔ Wrote 7 files to exports/report (revision b3:5e54b14f210a…)
```

`data.json`、`iwafune.typ`、`example.typ` と、履歴・軌道・地上軌跡の項目があれば SVG の図を入れた `figs/` ディレクトリを書きます。再出力時は、前回の書き出しが書いた図のうち今回の出力に無いものだけを削除します。`.fune-report-figures` には図ごとに、書いた内容そのもののハッシュを記録します。記録にある図を消すのは、ファイルの内容がそのときのままの場合だけです。利用者が編集・差し替えた図、読めないファイル、普通のファイルでないものは消さず、記録から外します。`figs/` の中の他のファイルは残し、記録のうち消すのは `figs/` 直下の `*.svg` だけです。同じパスに複数のハッシュを記録することがあり、内容がそのどれかと一致する図は消します。図を書く前に、前のハッシュをすべて残したまま、これから書く内容のハッシュと一緒に今回の図を記録するので、書き出しが中断・失敗した場合（たとえば `figs/` が読み取り専用のとき、書き直す図に届く前に失敗したとき）でも、利用者の同名のファイルを自分のものにすることはなく、ディスクに残った図は次の書き出しで片付きます。後から置かれたファイルは内容が違うので消されません。書き出しが成功した後の記録には、各図の新しいハッシュだけが残ります。出力のファイルはどれも、すぐ隣の新しい一時ファイル（`.fune-tmp-<pid>-<連番>` という短い名前なので、図の名前が長くてもファイル名の長さの上限を超えません）へ書いてから名前を変えて置くので、書き込みに失敗しても、書きかけのファイルが残ることはありません。置き換えるファイルの権限は引き継ぎます（0600 に絞った `data.json` は 0600 のままです）。書き出しが途中で止まると `.fune-tmp-` で始まるファイルが残ることがあります。次の書き出しはそれを一覧も削除もしない（似た名前の自分のファイルは安全）ので、手で消してください。今回の出力にある図と同じパスのファイルは、利用者が編集していても無条件に上書きします。編集した図は、再出力の前に別の場所へ移してください。消せなかった図も記録に残し、記録は一時ファイルを経て置き換えます（毎回新しく作り、そこにシンボリックリンクがあれば、たどらずに置き換えます）。途中で失敗・中断した書き出しも次の書き出しで片付きます。古いバージョンが書いた記録にはハッシュが無いので、その図は消さなくなり、このバージョンでの最初の書き出しで記録が置き換わります。不要なら手で消してください。同じ出力先への書き出しは 1 つずつ走ります（出力先の `.fune-report-lock` で待ちます）。記録を読めない場合と図を消せない場合、コマンドはエラーを返します。書き出しは出力先にロックと記録の一時ファイルを作るので、既存のファイルを書き換えるだけのときも、出力先にファイルを作る権限が要ります。作れない出力先なら、`--out` で書き込める専用の出力先を指定してください。

オプションは次のとおりです。

| オプション | 意味 |
|---|---|
| `--out <DIR>` | 出力先のディレクトリ。既定はプロジェクトのルート下の `exports/report` です |
| `--case <ID>` | ケースに依存する項目を書き出す解析ケース。複数なら繰り返します。省くと、解析の既定のケースを 1 回使います |
| `--item <NAME>` | 書き出す項目: `mass`、`mode-power`、`power-channels`、`link-budget`、`thermal-result`、`thermal-history`、`power-history`、`orbit`、`ground-track`、`joints`。複数なら繰り返します。省くとすべての項目です（`ground-track` は、フェーズ（フェーズが無い設計は設計の軌道）が地球か月のまわりを回るときと、軌道が 1 つも作れないときだけ、`power-channels` は、電源のネットに給電する部品か、空きの電源のポートを持つ PCDU があるときだけ、`joints` は、設計に関節を持つ部品があるときだけ） |
| `--lang <ja\|en>` | 見出し、図表のキャプション、注記の言語。既定は `en` です |

```console
$ fune report export --out exports/mass --item mass --lang ja
✔ Wrote 3 files to exports/mass (revision b3:5e54b14f210a…)
```

表の項目を 1 つだけ書き出すと、ファイルは 3 つで、図はありません。未知の項目は有効な項目の一覧つきで拒否されます。詳細は[レポートの書き出し](../../report.md)にあります。

## 形状データを書き出す

`fune geometry export` は、すべての部品の形、配置、質量、発熱、表面の光学特性を JSON に書き出します。iwafune の外の CAD や解析ツールで使うためのものです。設計は何も変えません。

```console
$ fune geometry export --out exports/geometry.json
✔ Wrote 38 parts to exports/geometry.json (revision b3:9d0dc8d44acf…)
 Not in the export   Value
───────────────────────────────────
 HTR_BAT.size        Part envelope
 HTR_CAM.size        Part envelope
```

| オプション | 意味 |
|---|---|
| `--out <FILE>` | 書き出すファイル。`fune.toml` のような設計のファイルと、設計の中のシンボリックリンクが指すファイルには書きません。省くと標準出力に書きます |
| `--configuration <ID>` | この形態の配置で書き出します。省くと部品自身の姿勢を使います |

形式は仮の版です。[形状データの書き出し](../geometry.md)で説明しています。

## 部品の実際の形を見せる

設計の `shapes/` に GLB ファイルを置き、部品にその名前を書きます。配置のページは、箱の代わりにその形を描きます。

```bash
fune geometry shape stt.glb                                 # check shapes/stt.glb
fune set STT.shape_file stt.glb
fune set STT.shape_file_rotation "0 0 90 deg"               # only if its axes differ from the part's
```

解析はこのファイルを使いません。決まりは[モデルの文書](../model.md)の「形状ファイル」にあります。

## データセット

```console
$ fune data status
 ID                 State               Size      Loaded   Location
─────────────────────────────────────────────────────────────────────────────────────────
 de440              ✔ SHA-256 matches   20.7 MB   yes      ~/.cache/iwafune/data/de440.bin
 …
 space_weather      not fetched               —   —        ~/.cache/iwafune/data/SW-All.csv
Fetch: fune data fetch space_weather
```

`fune data status` は任意のデータセット（天体暦、宇宙天気、放射線データ）を、状態、サイズ、場所つきで一覧にします。`fune data fetch <ID>` は 1 つをダウンロードします。 `fune --json data fetch <ID>` の標準出力には、取得後の状態を JSON で返します。`fune data space-weather <DATE>` は、日付の F10.7 と Ap を調べ、値がダウンロードした表から来たのか、プリセットから来たのかを示します。表とコマンドは[インストール](install.md#任意のデータセット)を参照してください。

リリースのデータの登録に失敗した場合、検証に通ったファイルを取得し直すと、取得を実行したプロセスで登録を再試行します。実行中のサーバーで再試行するには、GUI の設定から取得します（`POST /data/{id}/fetch`）。別のプロセスの `fune data fetch` はキャッシュに置くだけで、サーバーは次に起動したときに読み込みます。

## 共有カタログ

共有カタログは`catalog/` ディレクトリ（と、必要なら `sources/`）を持つ git リポジトリです。使うには次のようにします。

```console
$ fune catalog source add shared --git file:///srv/shared-catalog --rev main
  modified fune.toml
✔ Wrote 1 files  rev b3:d13744bad82d
catalog.not_locked

  × The commit of shared catalog `shared` is not in catalog.lock. Run `fune catalog fetch` to fetch it, then commit catalog.lock
…
Added shared catalog `shared` to fune.toml (not fetched yet). Run `fune catalog fetch`, then commit catalog.lock
$ fune catalog fetch
 Catalog   git                          rev    commit         Previous commit
───────────────────────────────────────────────────────────────────────────────
 shared    file:///srv/shared-catalog   main   668d80223e1a   —
+ shared/rw_10
✔ Rewrote catalog.lock (commit it)
$ fune catalog ls
 ID              Subsystem   Kind             Name                                          Model   Attributes
───────────────────────────────────────────────────────────────────────────────────────────────────────────────
 local/bat_2s    power       battery          Li-ion 2S pack                                                 3
 …
 shared/rw_10    aocs        reaction_wheel   Reaction wheel, 10 mN*m*s class (fictional)                    1
```

リポジトリのパスは省略しています。実際には `https` か `ssh` の URL を使ってください。URL は`git` が取得できるものなら何でも使えます。認証は git の設定に従います。

項目は `<名前>/<ID>` という名前で、読み取り専用です。ほかの項目と同じように使えます。`fune part add RW_X --catalog shared/rw_10 --group aocs` のようにします。`fune.toml` と `catalog.lock` をコミットしてください。コミットは `catalog.lock` に固定され、取得したファイルは `.fune/` の下にキャッシュされます。

共有カタログの取得と更新では、git の呼び出しごとに 5 分の期限があります。期限を過ぎると、どの git コマンドがタイムアウトしたかを表示して処理を終了します。git が起動したプロセスは、期限のあとも残ってパイプを開いたままにすることがあります。これが残りすぎると、`fune gui` は、そのプロセスが終わるか `fune gui` を起動し直すまで、そのプロジェクトの取得と更新を断ります。

`.fune/catalogs/` の下のキャッシュのディレクトリが読めないとき（権限を変えたあとなど）は、`fune catalog fetch` 以外のコマンドはその誤りで止まります。古い版と新しい版を比べる `fune catalog update` も同じです（古いキャッシュを読めなければ比べられません）。`fune catalog fetch` は読めないキャッシュを飛ばし、消して、作り直すので、キャッシュの修復にも使えます。古い版のキャッシュが読めない・無いときは、結果に「前の版と比べられなかった」と出し（`--json` では `items_compared` が false）、品の変更は並べません。作り直したキャッシュが「すべて追加」と取り違えられないためです。`fune catalog update` には更新するカタログの古い版が要るので、`catalog.lock` の commit のキャッシュが無ければ、先にその commit を `catalog.lock` に記録した取得元から取得して置きます（`fune.toml` の `git` を変えたあとでも、古い版はそこにあります）。そのため `update` は、`fune.toml` が別の取得元を指していても、`catalog.lock` に記録した取得元に接続することがあります。ほかの共有カタログの古い版は取得しません。ほかの共有カタログの commit が同じ実行で動き（`catalog.lock` の記録が `fune.toml` と一致しなかったとき）、その古い版がキャッシュに無ければ、このときも「前の版と比べられなかった」と出します。更新するカタログの古い commit がどこからも取得できない（古い取得元が無く、手元のリポジトリの写しにも無い）ときも、そのカタログは新しい commit へ進み、前の版と比べられなかったと出します。ほかの共有カタログのうち `catalog.lock` が `fune.toml` と一致するものは固定した commit のままなので、その commit は引き続き要ります。キャッシュに無く取得もできなければ、`update` は誤りで止まり、`catalog.lock` は変わりません。そのカタログについて `catalog.lock` が `fune.toml` と一致していれば、固定した commit を取り出します。一致しない（または lock が無い）ときは `rev` を解決し直すので、commit が変わって `catalog.lock` が書き換わることがあります。取得したカタログが読めない（UTF-8 でないファイルなど）ときは、`catalog.lock` を書く前に拒みます。キャッシュの修復はシンボリックリンクをたどりません。`.fune`、`.fune/catalogs`、その下のカタログのディレクトリのどれかがリンクなら、誤りで止まります。

リポジトリの新しいコミットへ移るにはカタログを更新します。コマンドは何が変わったかを示します。

```console
$ fune catalog update shared
 Catalog   git                          rev    commit         Previous commit
───────────────────────────────────────────────────────────────────────────────
 shared    file:///srv/shared-catalog   main   90cdb29c85f2   668d80223e1a
~ shared/rw_10
    attr.mass: 150 g → 160 g
✔ Rewrote catalog.lock (commit it)
```

`fune catalog source rm shared` はカタログを削除します。部品がその項目を使っている間は拒否されます。

```console
$ fune catalog source rm shared
✖ Invalid input: Items of catalog `shared` are used by part RW_T so it cannot be removed. Re-point or delete the users first
```

`fune catalog source add-local <NAME> --path <DIR>` は、このプロジェクトの中にある別のカタログを追加します。ディレクトリは `vendor_parts` のような名前で、`parts` のようにプロジェクトの構成が使う名前は使えません。項目は `<NAME>/<ID>` という名前になります。ディレクトリは最初の項目を追加したときに作られます。

```console
$ fune catalog source add-local vendor --path vendor_parts --dry-run
--- a/fune.toml
+++ b/fune.toml
@@ -9,5 +9,9 @@
 name = "local"
 path = "catalog"

+[[catalog]]
+name = "vendor"
+path = "vendor_parts"
+
 [modes]
 order = ["NOMINAL", "MISSION", "DOWNLINK", "SAFE"]
✔ dry-run: 1 files would change (nothing written)
```

CI では検査の前に、ロックを変えずに、ロックされたコミットを取得します。

```console
$ fune catalog fetch --locked
 Catalog   git                          rev    commit         Previous commit
───────────────────────────────────────────────────────────────────────────────
 shared    file:///srv/shared-catalog   main   668d80223e1a   (same)
✔ catalog.lock is unchanged
```

`--locked` は`catalog.lock` がないとき、または `fune.toml` と合わないときに失敗します。非公開のリポジトリでは`fune catalog fetch --locked` の前に、git がトークンで認証するようにします。

```yaml
      - uses: actions/checkout@v4
      - run: git config --global url."https://x-access-token:${{ secrets.CATALOG_TOKEN }}@github.com/".insteadOf "https://github.com/"
      - run: fune catalog fetch --locked
      - run: fune check
```

## エージェントスキル、更新、GUI

エージェントスキルです。`fune skill` はAI のコーディングエージェントに設計の扱い方を教えます。`fune skill show` はバイナリに同梱している指示文（`SKILL.md`）を表示します。`fune skill install` はそれをプロジェクトに書き込みます。

```console
$ fune skill show | head -4
---
name: fune
description: Edit and analyze satellite conceptual-design data with the `fune` CLI (a git-managed directory of TOML with a fune.toml at its root). Use it whenever you add or change parts, modes, ...
metadata:
$ fune skill install
✔ Installed the fune skill …: my-demo/.claude/skills/fune/SKILL.md
$ fune skill install
✔ The fune skill is up to date (…): my-demo/.claude/skills/fune/SKILL.md
```

もう一度インストールしても、ファイルが最新なら何もせず、別のバージョンが書いたものなら置き換えます。自分で編集していると、`--force` を付けない限り拒否されます（終了コード 3）。`--skills-dir <PATH>` を使うと、別のスキルのディレクトリにインストールします。指示文は編集は CLI だけで行うこと、`fune check` と `fune fmt --check` を実行すること、単位を書くことを求めています。

プログラムを更新します。`fune self-update --check` は、現在のバージョンと最新のバージョンを表示し、何も変えません。`fune self-update` は最新のリリースをインストールし、`fune self-update --version <MAJOR.MINOR.PATCH>` はそのバージョンをちょうどインストールします。`curl` と `tar` が必要で、プロジェクトの外でも動きます。[インストール](install.md#更新)を参照してください。

ふつうのコマンドも、新しいリリースを知らせます。標準エラーが端末で、いま使っているものより新しいリリースが分かっているときは、標準エラーに 1 行を出します。例: ``fune 0.13.0 is available (you have 0.12.0). Run `fune self-update` to update.`` 最新のリリースの問い合わせは 1 日に 1 回までで、お知らせは前回の問い合わせの結果です。標準エラーが端末でないとき、`CI` があるとき、コンテナの中、`--json` のとき、`fune self-update` 自身のとき、beta 版（`fune-beta`）のときは、問い合わせもお知らせもしません。止めるには `FUNE_NO_UPDATE_CHECK=1` を設定します。詳しくは[インストール](install.md#更新のお知らせ)を参照してください。

`--check --version <VERSION>` で指定した版を確認すると、表示されるインストールコマンドにもその版が入ります。

```console
$ fune self-update --check
Checking the latest release...
✔ fune … is already the latest version
```

GUI を起動します。`fune gui` はプロジェクトでローカルの Web サーバーを起動し、起動トークン付きの URL を表示し、ブラウザーで開きます。[GUI ガイド](gui.md)を参照してください。

| オプション | 意味 |
|---|---|
| `--port <PORT>` | ポート。既定は 3000 で、使用中で指定もないときは、次に空いているポートを使います |
| `--host <HOST>` | 待ち受けるアドレス。既定は `127.0.0.1` で、すべてのインターフェースなら `0.0.0.0` です |
| `--allow-host <NAME>` | `Host` ヘッダーで受け付ける名前か IP（繰り返せます）。別の名前でサーバーに接続するときに必要です。ほかの `Host` のリクエストには 403 を返します |
| `--no-open` | ブラウザーを開きません |
| `--no-token` | トークン認証を無効にします。API に接続できるクライアントはプロジェクトを読み書きできます |

ループバックの外で待ち受けると（`--host 0.0.0.0` を含む）、警告が出ます。暗号化されない HTTP を使うため、ネットワーク経由の接続では、通信を観測できる相手に GUI トークンが見えます。ローカルで使う場合は既定のループバックを使ってください。`127.0.0.2` のような個別のループバックアドレスを指定した場合は、起動 URL にそのアドレスを使います。

`FUNE_GUI_TOKEN` で開発やスクリプト用の固定トークンを設定できます。HTTP クライアントは `Authorization: Bearer <token>` ヘッダーで送ります。

## コマンド一覧

コマンドごとに 1 行で、`fune --help` と各サブコマンドのヘルプから取っています。どのコマンドも[グローバルオプション](#グローバルオプション)を受け付けます。編集には `--dry-run` と `--base-revision` が使えます。

| コマンド | 目的 |
|---|---|
| `fune init [DIR]` | 新しいプロジェクトを作ります（`--demo` で同梱のデモ衛星） |
| `fune check` | 設計データを検査します（エラーがあれば終了コード 1）。`--deny-warnings` |
| `fune gui` | GUI（ローカルの HTTP サーバー）を起動し、ブラウザーで開きます |
| `fune status` | プロジェクトの概要 |
| `fune part ls\|show\|add\|rm\|mv\|rename\|rename-group\|place\|point` | 部品 |
| `fune set <PATH> <VALUE>` | 値を設定します（`--source`、`--at`、`--note`、`--min`、`--max`） |
| `fune get <PATH>` | 値を表示します（`--state`） |
| `fune unset <PATH>` | 上書きした値を消して、カタログの値に戻します。解析ケースのフィールドを 1 つ消すこともできます |
| `fune attr ls\|add\|replace\|rename\|rm` | 属性の定義 |
| `fune kind ls\|add\|replace\|rename\|rm` | 種類の定義 |
| `fune mode ls\|table\|view\|add\|rm\|rename\|move\|duration\|timing\|set\|unset` | 運用モード |
| `fune thermal tables` | 熱結合、外面のコーティング、節点の温度（読み取り専用。編集は `fune set\|unset analysis.thermal.…`） |
| `fune sequence ls\|set\|rm` | 電力解析の、名前つきのモードシーケンス |
| `fune acknowledged add\|rm` | 確認済みの幾何の指摘: 箱モデルによる既知の見かけ上の重なりや、プルーム・視野の干渉 |
| `fune net ls\|add\|set\|unset\|replace\|rm\|rename\|connect\|disconnect` | ネット（電気的な接続） |
| `fune setting ls\|set\|unset` | `conditions/`、`analysis/`、`budget/` の設定 |
| `fune catalog ls\|show\|fetch\|update\|add\|set\|unset\|rm\|rename\|mv\|source` | カタログの項目と、カタログの由来（`source add\|add-local\|rm`） |
| `fune case ls\|set\|from-eclipse\|from-sun-distance\|from-geometry\|set-phase\|unset-phase\|set-epoch\|unset-epoch\|rm\|rename` | 解析ケース |
| `fune source ls\|set\|rm\|rename\|mv` | 出典の登録簿 |
| `fune harness ls\|set\|rm\|rename` | ハーネスのセグメント |
| `fune maneuver ls\|add\|set\|rm\|rename\|set-window` | マヌーバ |
| `fune phase ls\|show\|add\|set\|rm\|rename\|set-field\|unset-field\|copy-orbit\|unset-orbit\|unset-law` | ミッションのフェーズ |
| `fune orbit view` | 軌道ビューアのデータ（読み取り専用） |
| `fune configuration ls\|show\|add\|set\|rm\|rename\|unset-pose` | 形態: 収納状態や展開状態など、部品の姿勢に名前を付けた重ね合わせ |
| `fune table import` | 状態の表: CCSDS OEM のファイルを `tables/` に取り込みます |
| `fune ground add\|rm\|rename` | 地上局 |
| `fune link add\|rm\|rename` | 通信リンク |
| `fune project set\|unset` | プロジェクトの設定（`fune.toml` の `name`、`label`） |
| `fune requirement ls\|compliance\|add\|set\|rm` | 要求と適合表 |
| `fune view ls\|set\|rm\|reset\|edge-set\|edge-reset` | 図の配置（システム図の節点の位置） |
| `fune units ls\|parse\|format` | 単位 |
| `fune fmt` | 設計ファイルを整形します。`--check` は報告だけです |
| `fune history` | `fune undo` と `fune redo` が使う編集履歴を、古い順に一覧にします |
| `fune undo` | 直前の編集を取り消します |
| `fune redo` | 取り消した編集をやり直します |
| `fune analyze ls\|<ID>` | 解析を実行します（`--case`、`--configuration`、`--input`、`--ops`、`--detail`。自分で書いた解析では `--approve` と `--rerun` も） |
| `fune tool ls\|new\|add` | 自分で書いた解析を一覧にする、例から作る（`--rust`）、すでにあるコードを取り込む（`--id`） |
| `fune tool approve <ID>` | `tools/<ID>/` にある自分で書いた解析のコードを、このコンピューターで動かすことを許可します |
| `fune budget mass\|power\|data` | バジェット（`--case`、`--ops`） |
| `fune report export` | Typst 文書向けの報告書の表と図（`--out`、`--case`、`--item`、`--lang`） |
| `fune geometry export` | 外部ツール向けの部品の形状データの JSON（`--out`、`--configuration`） |
| `fune geometry shape <FILE>` | `shapes/` の形状ファイルを確かめる。`--out` で写す |
| `fune data status\|fetch\|space-weather` | 外部データ（天体暦、宇宙天気、放射線データ） |
| `fune self-update` | このバイナリを最新のリリースで置き換えます（`--check`、`--version`） |
| `fune skill show\|install` | `fune` の使い方を AI エージェントに教える指示文を表示、インストールします |
| `fune apply <FILE>` | Op の JSON を適用します（GUI と同じ形式） |
