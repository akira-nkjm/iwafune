# 自分の解析を書く

ペイロードの性能のように iwafune の解析に無い計算は、自分で書いて加えられます。Python で書くか、好きな言語で作ったプログラムを使います。入力は設計から取るので、同じ数値を 2 度書くことがありません。結果は、組み込みの解析と同じように、単位と判定を付けて表示します。

このページでは、デモの衛星（`fune init my-demo --demo`）を使って、カメラの地上分解能（ground sample distance）を計算する解析を作ります。設定ファイルのすべてのキーは[データモデル](../model.md#714-tools-自分で書いた解析)にあります。

## 用意するもの

Python の解析は [uv](https://docs.astral.sh/uv/) で動かします。Python 本体とパッケージは uv が用意します。先に [uv をインストール](https://docs.astral.sh/uv/getting-started/installation/)してください。自分でビルドしたプログラムを使うなら、uv は要りません。

## 作る

```console
$ fune tool new gsd
✔ Created tools/gsd
  gsd.py
  gsd.py.lock
  tool.toml
Next:
  fune tool approve gsd
  fune analyze tools.gsd
```

フォルダ `tools/gsd/` は設計の一部なので、ほかのファイルと一緒に git にコミットします。中には、そのままでも動く小さな例が入っています。これを自分の計算に書き換えます。

`tools/gsd/tool.toml` には、何を動かし、何を渡し、何が返るかを書きます。

```toml
label  = "Ground sample distance"
script = "gsd.py"

[inputs]
altitude = "conditions.orbit.altitude"

[outputs]
gsd = { dimension = "Length", label = "Ground sample distance" }
```

入力には、`fune set` と同じ設計のパスか、fune が計算した値（`{ analysis = "structure.mass_properties", value = "total_mass" }`）を書きます。無いパスは `fune check` が知らせます。部品の名前を変えると、入力も書き換わります。

`tools/gsd/gsd.py` が計算です。

```python
# /// script
# requires-python = ">=3.10"
# dependencies = []
# ///
from fune_tool import check, quantity, run

PIXEL_PITCH_UM = 5.5
FOCAL_LENGTH_MM = 580.0
LIMIT_M = 6.0


def gsd(altitude):
    metres = altitude.value("km") * PIXEL_PITCH_UM / FOCAL_LENGTH_MM
    verdict = "ok" if metres <= LIMIT_M else "violation"
    checks = [
        check("gsd", verdict, f"{metres:.2f} m, limit {LIMIT_M} m", margin=1 - metres / LIMIT_M)
    ]
    return {"gsd": quantity(metres, "m")}, checks


run(gsd)
```

`fune_tool` は fune に付いてくるので、インストールは要りません。使わなくてもかまいませんが、使うと便利です。式に合う単位で数を取り出せて、単位が合わなければそこで止まります。たとえば `altitude.value("kg")` と書くと、間違った数値を返さずに、`kg is not a unit of Length` という理由で失敗します。使い方と、使わずに書く方法は[自分で書いた解析との受け渡し](../tool-protocol.md)にあります。

パッケージを使うには、`dependencies` に `["numpy>=2"]` のように書き、フォルダの中で `uv lock --script gsd.py` を実行します。

## 許可して動かす

コードはあなたの権限で動きます。そのため、fune は許可を受けたコードだけを動かします。

```console
$ fune analyze tools.gsd --approve
✔ Approved tools.gsd for the first time
…
✔ tools.gsd ran
 Output                         Value
───────────────────────────────────────
 Ground sample distance (gsd)   5.22 m
 Verdict   Item   Detail
──────────────────────────────────────
 ✔ ok      gsd    5.22 m, limit 6.0 m
Use --json for the full result and the log
```

`--approve` は、自分でコードを書いている間に便利です。ほかの人のコードは、先に読んでから `fune tool approve gsd` で許可してください。フォルダの中身が変わると、許可を取り直します。変わったファイルの名前はメッセージに出ます。

`--case` を付けると、組み込みの解析と同じように、解析ケースの条件で動かします。結果は残しておき、入力かコードが変わるまでは同じ結果を表示します。`--rerun` を付けると動かし直します。

`fune tool ls` は、自分の解析の一覧です。コードを許可してあるかと、残っている結果が今の設計に合っているかが分かります。

```console
$ fune tool ls
 ID          Name                     Runs     Code       Results
──────────────────────────────────────────────────────────────────
 tools.gsd   Ground sample distance   gsd.py   approved   no case: ok
```

`outdated` は、その後で入力かコードが変わったという意味です。もう一度動かしてください。

## 要求を確かめるのに使う

要求の確かめる先に、組み込みの解析と同じように、自分の解析の判定を指定できます。

```bash
fune requirement add R_GSD --statement "The ground sample distance shall be 6 m or better." \
  --quantity Length --kind at_most --value "6 m" --analysis tools.gsd --check gsd
```

判定は、コードが返したものをそのまま使います。fune は、要求の値をコードに渡さず、出力と比べることもしません。コードの中の限度を、要求の値にそろえておいてください。

`fune requirement compliance` はコードを動かしません。コードを許可してあり、その後に何も変わっていなければ、残っている結果を使います。それ以外の要求は `not verified`（未検証）になり、実行するコマンドを表に示します。

### CI で動かす

CI のジョブには許可も前の結果も無いので、`--run-tools` を付けて、コードを動かすように指示します。

```yaml
on: [pull_request]          # not pull_request_target

jobs:
  requirements:
    runs-on: ubuntu-latest
    container: ghcr.io/akira-nkjm/fune:latest
    permissions:
      contents: read
      packages: read
    steps:
      - uses: actions/checkout@v4
        with:
          persist-credentials: false
      - run: fune check
      - run: fune requirement compliance --run-tools --deny-unverified
```

コンテナイメージには uv が入っています。`--deny-unverified` を付けると、解析を動かせなかったときにもジョブが失敗します。

`--run-tools` は、設計の中のコードを確認なしで動かします。プルリクエストでは、そのプルリクエストのコードが動きます。テストを動かすジョブと同じように扱ってください。

- `pull_request` で起動し、`pull_request_target` は使わないでください。リポジトリの秘密情報が、フォークのコードに渡ってしまいます。
- このジョブには秘密情報を渡さず、`persist-credentials: false` を付けておきます。非公開の[共有カタログ](cli.md#共有カタログ)の取得にトークンが要るときは、別のジョブで取得し、`.fune/catalogs/` を artifact として渡します。
- Rust の解析は、前のステップかジョブでビルドします。コンテナに Rust は入っていません。artifact にすると実行の権限が消えるので、`chmod +x` で付け直してください。

## すでにあるコードを使う

```bash
fune tool add ~/work/snr.py             # copies it to tools/snr/
fune tool add build/snr --id snr_fast   # a program works too
```

fune が写すのは、そのファイルと、隣にロックファイルがあればそれだけです。表やモジュールなど、ほかに要るファイルは自分でフォルダに写してください。その後で `tool.toml` に入力と出力を書き、スクリプトの最後で自分の関数を `run` に渡します。

## Rust などほかの言語で書く

`fune tool new link_check --rust` で、そのまま動く小さな Cargo のパッケージができます。fune はビルドをしません。許可する前と、コードを変えるたびに、フォルダの中で `cargo build --release` を実行してください。フォルダ `target/` は git に入れないので、プログラムはそれぞれのコンピューターでビルドします。

どの言語でも、プログラムは JSON のファイルを 1 つ読み、もう 1 つに結果を書きます。形式は[自分で書いた解析との受け渡し](../tool-protocol.md)にあります。

## 動かないとき

| メッセージ | すること |
|---|---|
| `missing inputs` | 設計にまだ値がありません。メッセージに出るコマンドで設定します |
| `is not approved on this computer` | コードを読んでから `fune tool approve <ID>` を実行します |
| `the lock file … does not exist`、または uv が環境を用意できない | 解析のフォルダの中で `uv lock --script <ファイル>` を実行します。`dependencies` を変えたときも同じです |
| `took longer than 60 s` | `tool.toml` に長い時間制限を書きます。`timeout = { value = 5, unit = "min" }` |
| `is not a unit of …` | 入力が、コードの想定と違う種類の量です。`tool.toml` のパスとコードを見比べてください |

コードの中で `print` したものは、記録として残ります。解析が失敗したときに表示し、`--json` の出力にも入ります。
