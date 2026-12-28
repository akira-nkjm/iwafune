# 形状データの書き出し

`fune geometry export` は、すべての部品の形、配置、特性を 1 つの JSON 文書に書き出します。この文書は、特定の CAD や解析ツールに依存しません。iwafune の外のツールがこれを読んで CAD、熱、構造のモデルを作れるので、寸法や位置を手で写す必要がなくなります。設計は何も変えません。

```bash
fune geometry export                                        # to standard output
fune geometry export --out exports/geometry.json            # to a file, with a list of what is missing
fune geometry export --configuration STOWED --out exports/stowed.json
```

`GET /api/v1/geometry/export?configuration=STOWED` も同じ文書を返します。

元になるのは設計データです。個別のツールの入力への変換は、iwafune の外で行います。3D 表示に使う部品の[形状ファイル](model.md)は、この文書に入りません。

**形式は仮の版です。** `version` は 0 で、実際のツールで試しているあいだは、欄を予告なく変えることがあります。版 1 からは、欄を消すか意味を変えるときに版を上げます。欄を足すだけなら上げません。読む側は `format` と `version` を確かめ、知らない欄は無視してください。

## 単位と座標

- 値は SI です: m、kg、W、K、J/(kg·K)。比は 0 から 1 です。
- `position` は、部品の原点（外接する箱の中心）の機体座標系での位置です。
- `orientation` は単位クォータニオン `[w, x, y, z]` で、部品座標系のベクトルを機体座標系へ回します。部品の点 `p` は、機体座標系で `position + orientation · p` にあります。
- 機体座標系は、根の部品（取付先を持たない部品）を置く座標系です。座標系はすべて右手系です。
- 位置と姿勢には、取付の連鎖がすべて入っています。`mount` は参考の情報なので、もう一度適用しないでください。
- 姿勢は、設計に書かれたものを、部品を動かす `fixed` の関節の `angle` だけ回したものです（質量特性と同じです）。読めない角度と `range` の外の角度は `missing` に並べ、その関節は角度 0 のままにします。`sun_tracking` の関節も角度 0 のままです。展開や収納の状態を書き出すには、形態を選びます。

## 文書

| 欄 | 意味 |
|---|---|
| `format` | `fune-geometry` |
| `version` | 形式の版。0 は仮の版 |
| `project` | プロジェクトの名前 |
| `revision` | 設計の revision。revision と形態が同じなら、文書も同じ |
| `configuration` | 配置に使った形態。部品自身の姿勢を使ったときは `null` |
| `parts` | すべての部品（ID の順） |
| `missing` | 文書に入っていない値（後述） |

## 部品

| 欄 | 意味 |
|---|---|
| `id`、`label`、`kind` | ID、表示名、種別。ID は、部品を設計と対応づけ直すときの鍵 |
| `count` | 台数。どれも同じ位置にある。質量と発熱は 1 台あたり |
| `shape` | `box`、`cylinder_x`、`cylinder_y`、`cylinder_z`（文字は部品座標系での軸）、`sphere`。外接する箱 `size` に内接する。辺の長さが違えば、円柱は楕円柱、球は楕円体 |
| `size` | 外接する箱の、部品の x、y、z に沿った辺の長さ [m] |
| `position`、`orientation` | 前述 |
| `mount` | 取付先の部品（`on`）と取付点（`point`）。無ければ `null` |
| `mass` | 1 台の質量 [kg]。推薬は含まない |
| `material` | `analysis/structure.toml` の材料の名前 |
| `thickness` | パネルの板厚 [m] |
| `specific_heat` | 比熱 [J/(kg·K)] |
| `temp_op`、`temp_survival` | 動作と生存の許容温度 `[最低, 最高]` [K] |
| `dissipation` | 1 台の発熱 [W]。`by_state` は状態ごとの値、`default` は `by_state` に無い状態の値。電力を持たない部品は `null`。熱解析と同じく、電力に `heat_fraction` を掛けた値か、電力から RF 出力を引いた値。サーモスタット付きのヒータでは、平均ではなくオンのあいだの発熱 |
| `optics` | 外側の表面の、太陽光の吸収率と赤外の放射率。`coatings` が空でなければ、一様な 2 つの値の代わりに、その表面材と面積割合を使う |

不確かさを持つ値は、公称値です。

## 入っていない値

`null` は、値が設計に無いか、読めないことを表します。部品そのものは、必ず `parts` に残ります。`missing` には、次の値を、部品、値のパス、理由とともに並べます。

- 書かれていない寸法と質量。これが無いとモデルを作れないためです。
- 上の表のほかの値のうち、書かれているのに読めないもの（単位の誤りなど）。熱になる割合か RF 出力が読めないときは、電力の全部を発熱と取り違えないように、`dissipation` を `null` にします。

ほかの値は、書かれていないだけなら `null` になり、一覧には出ません。`missing` が空でなくても書き出しは成功するので、使う前に確かめてください。

## 含まないもの

- 切り欠き、締結具、ハニカムパネルの層。iwafune はこれらのデータを持っていません。
- 関節の軸と範囲、視野、ノズル、熱の結合、材料の名前に対応する物性値。
- ほかのツールで変えた配置の読み戻し。
