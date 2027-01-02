# 自分で書いた解析との受け渡し（`fune-tool/1`）

このページは、`tools/<ID>/` の解析（[model.md §7.14](model.md#714-tools-自分で書いた解析)）のコードに fune が入力を渡し、結果を受け取る形式を説明します。
**fune はまだコードを動かしません**（#787）。形式、単位の表、Python の補助ライブラリまでができていて、それを使うコマンドは次に入ります。

補助ライブラリを使わずに Python で書くときや、Rust などほかの言語で書くときに、このページが要ります。補助ライブラリを使うなら、最初の節だけで足ります。

## Python で書く: `fune_tool`

`fune_tool` は 1 つのファイルです。fune がコードから import できる場所に置くので、インストールは要らず、版も必ず合います。使うかどうかは自由です。使うと、次の点が楽になります。

- 関数だけを書けば済みます。引数は `[inputs]` の名前で、出力を dict で返します。
- 式で使う単位で数を取り出せます。換算は書きません。`mass.value("g")` でも `mass.value("kg")` でも読めます。
- 種類の違う量の単位で取り出すと、計算が止まります。`tool.toml` のパスやコードの単位を間違えても、誤った数にはなりません。`mass.value("mm")` はエラーで、単位を書いていない `mass * 2` もエラーです。
- 手元の単位のまま値を返せます（`quantity(41.2, "dB")`）。

```python
from fune_tool import check, quantity, run


def drag(altitude, total):
    h = altitude.value("km")
    m = total.value("kg")
    force = 1e-6 * m / h                          # your formula
    return {"force": quantity(force, "mN")}, [
        check("force_limit", "ok", "far below the limit"),
    ]


run(drag)
```

- `run(関数)` が関数を呼び、結果を fune に渡します。関数がエラーを出したときと、引数が `[inputs]` の名前と合わないときは、その理由で解析が失敗します。
- 関数は dict か、dict と `check(key, verdict, message, label=…, margin=…)` のリストを返します。判定は `"ok"`、`"warning"`、`"violation"` です。
- ベクトルはリストです。`position.value("mm")` は `[x, y, z]` になります。範囲は `{"min": …, "max": …}` です。曲線は `curve.at` と `curve.values` の 2 つの量を持ちます。
- 文字列、真偽値、単位の無い整数は、そのまま届きます。NumPy の配列と数は、そのまま返せます。
- `context()` で、実行のケース、形態、不確かさの側が分かります。
- `print` を使っても問題ありません。記録に残るだけで、結果には混ざりません。

見つけられない間違いもあります。取り出した後の数を別の単位のつもりで使うことと、種類が同じ量の取り違え（違う部品の質量など）です。

## ファイル

fune は、2 つの環境変数を付けてコードを起動します。標準出力と標準エラーは、記録としてだけ扱います。

| 変数 | 中身 |
|---|---|
| `FUNE_TOOL_REQUEST` | 入力の JSON ファイルのパス |
| `FUNE_TOOL_RESPONSE` | コードが結果の JSON を書く場所のパス |

どちらも UTF-8 です。知らない欄は無視してください。欄は増えることがあり、意味が変わるときだけ `fune-tool/2` になります。

## 入力

```json
{
  "protocol": "fune-tool/1",
  "tool": "tools.drag",
  "context": { "case": "hot", "configuration": null, "side": "max" },
  "inputs": {
    "altitude": { "value": 500000.0, "unit": "m", "dimension": "Length" },
    "torque": { "value": 0.002, "unit": "N*m", "dimension": "Torque", "reject": ["J", "Wh", "eV", "W"] }
  },
  "units": {
    "g": { "scale": 0.001, "dim": [0, 1, 0, 0, 0, 0, 0, 0, 0] },
    "mm": { "scale": 0.001, "dim": [1, 0, 0, 0, 0, 0, 0, 0, 0], "base": "m" }
  }
}
```

- **単位を持つ値**には、SI の `value`、その SI の単位 `unit`（無次元なら空の文字列）、量の名前 `dimension`（名前が無ければ単位式）があります。`value` は、数、数の配列（ベクトル、またはテンソルの行の並び）、`{ "min", "max" }` のどれかです。dB の値は、線形の比で届きます。
- **曲線**は `{ "at": …, "values": … }` で、どちらも単位を持つ値です。
- **ほかの値**（文字列、真偽値、整数）は、普通の JSON です。
- `reject` は、次元が同じでもこの量の単位ではない記号です。トルクは `J` では表さず、温度差は `degC` では表しません。
- `side` は、不確かさの幅のどちらの側を選んだか（`nominal`、`min`、`max`）です。選んだ値だけを渡します。
- `units` は、fune が読める記号の表で、SI 接頭辞を付けたものも入っています。SI の値は `value × scale + offset`、`log` があれば `scale × 10^(value / log)` です。`offset` は 0 なら省きます。`dim` は、長さ、質量、時間、電流、温度、物質量、光度、角度、情報量の指数です。`base` は接頭辞を除いた記号で、`reject` と比べるときに使います。
- `g/cm^3` のような式は、表にありません。受け付けるなら、`*`、`/`、`^`、括弧を左から順に読んでください。

## 結果

```json
{
  "protocol": "fune-tool/1",
  "status": "ok",
  "output": { "force": { "value": 1.2, "unit": "mN" }, "note": "anything" },
  "checks": [
    { "key": "force_limit", "label": "Drag force", "verdict": "ok", "message": "1.2 mN, limit 5 mN", "margin": 0.76 }
  ]
}
```

- `status` は `ok` か `failed` です。`failed` のときは、理由を `error` に書きます。
- **`tool.toml` の `[outputs]` に書いた出力は、すべて必要です。** `value` に `unit` を付けて返します。宣言した量の単位ならどれでもよく、fune が SI に直します。単位が無いときと、別の量の単位のときは、失敗になります。
- `output` のほかの値は、どんな形でもかまいません。fune にとっては単位の無い値です。
- `checks` には `key` と `verdict` が必要で、同じ `key` は 1 回だけ使えます。`margin` は限度までの余裕で、小さいほど厳しく、負なら満たしていません。
- NaN と無限大は JSON に書けません。代わりに `failed` を返してください。
