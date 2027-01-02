# iwafune の開発

このページは iwafune 自体をビルドしたり変更したりする人向けです。使い方は [README](../../README.md) を見てください。
貢献のルール（構造、コーディング規約、ワークフロー）は [CONTRIBUTING.md](../../CONTRIBUTING.md) にあり、このページでは繰り返しません。

## ソースからのビルド

必要なもの: Rust 1.101 以降（edition 2024）、Node.js 24 以降、pnpm。

```bash
pnpm -C web install && pnpm -C web build                       # build the GUI (the fune binary embeds web/dist when it is compiled)
cargo run -p fune-cli -- -C fixtures/demo-6u gui                # open the GUI on the demo 6U satellite
cargo run -p fune-cli -- -C fixtures/demo-6u part ls            # list parts from the CLI
cargo run -p fune-cli -- -C fixtures/demo-6u analyze power.energy_balance
```

## リポジトリの構成

| パス | 内容 |
|---|---|
| `crates/lib/units` (`sat-units`) | 単位、次元、型付きの量 |
| `crates/lib/astro` (`sat-astro`) | 数学、積分器、時刻、軌道、天体暦、蝕、地球のモデル、姿勢則、放射線帯と遮蔽 |
| `crates/lib/checkkey` (`sat-checkkey`) | 解析の判定のキーの書式。解析とモデルが共有する |
| `crates/lib/analysis` (`sat-analysis`) | 型付きの SI 入出力を持つサブシステム解析。設計モデルを知らない |
| `crates/app/model` (`fune-model`) | 設計データの型、組み込みの語彙、解決と検証 |
| `crates/app/store` (`fune-store`) | TOML ディレクトリの読み書き、リビジョン、ロック |
| `crates/app/ops` (`fune-ops`) | 編集の唯一の入口である `Op`。計画、適用、CLI コマンドへの変換 |
| `crates/app/projection` (`fune-projection`) | 解決した設計から解析の入力への変換と、不足入力の一覧 |
| `crates/app/service` (`fune-service`) | CLI と HTTP API が呼ぶすべての関数と、その型（TypeScript に書き出す） |
| `crates/app/server` (`fune-server`) | HTTP API（axum）と組み込みの GUI |
| `crates/app/report` (`fune-report`) | レポートの書き出し。表と図のデータモデル、SVG のグラフ、Typst モジュール |
| `crates/app/cli` (`fune-cli`) | `fune` コマンド |
| `crates/xtask` (`xtask`) | `cargo xtask check`。アーキテクチャのルール |
| `web/` | GUI（React、TypeScript） |
| `fixtures/demo-6u` | デモの 6U 衛星 |
| `docs/` | ユーザーガイド（`guide/`）、解析（`analyses/`）、データモデル、アーキテクチャとレジストリ、レポートの書き出し、捕捉放射線のデータ、ロードマップ。日本語版は `ja/` |

`crates/lib/*` は `crates/app/*` に依存しません。`cargo xtask check` は、依存の向きと、[architecture/registry.md](architecture/registry.md) に記録した「1 つの機能は 1 か所に置く」ルールを検査します。
編集はすべて `Op` で、CLI と HTTP API は同じサービス関数を呼びます。同じ編集をどちらで行っても、バイト単位で同一のファイルが書かれることをパリティテストが確かめます。全体の設計は [architecture.md](architecture.md) にあります。

## 開発用コマンド

```bash
cargo xtask check                              # dependency and registry rules
cargo test --workspace
cargo clippy --all-targets -- -D warnings
pnpm -C web lint && pnpm -C web typecheck && pnpm -C web test
cargo test -p fune-service export_ts           # regenerate web/src/api/gen after changing API types
```

`fune-cli`、`fune-service`、`fune-ops` の統合テストは、クレートごとに 1 つのテストプログラムとしてビルドします。`tests/it/main.rs` が隣のテストファイルをモジュールとして並べるので、クレートのリンクは 1 回で済み、テストは並列に走ります。テストファイルは `tests/it/` に足し、`main.rs` に `mod` の行を足します。1 つのファイルだけ実行するには `cargo test -p fune-cli --test it parity_text::` とします。同じプログラムのテストはプロセスを共有するので、プロセス全体の状態（環境変数、カレントディレクトリ、一度だけ登録するデータ）を変えてはいけません。取得した放射線データを読み込むテストのように変える必要があるものは、`tests/` の直下に独立したファイルのまま置きます。

捕捉放射線と遮蔽線量の計算のテストには、`fune data fetch radiation` で入るファイルが要るものがあります。ファイルが無ければ `SKIPPED` と表示して成功扱いになります。動かすには、データをディレクトリに取得し、その場所を `IWAFUNE_DATA_DIR` に設定します。

```bash
export IWAFUNE_DATA_DIR=/tmp/iwafune-data
cargo run -p fune-cli -- data fetch radiation                      # needs gh
IWAFUNE_REQUIRE_RADIATION_DATA=1 cargo test --workspace            # a test that does not find its file fails instead of skipping
```

CI の `rust` ジョブもこの方法でテストを実行します。

利用者が書いた Python の解析を動かすテストには、[uv](https://docs.astral.sh/uv/) が要ります。uv が無ければ `SKIPPED` と表示して成功扱いになります。CI のように `CI` が設定されていれば、失敗します。

CI はアーキテクチャの検査、Rust の検査（フォーマット、clippy、パリティテストと生成した型の検査を含むテスト）、Web の検査（lint、型検査、テスト、ビルド）を実行します。`develop` と `main` への push では、さらにリリースバイナリをビルドし、CLI と HTTP サーバーをスモークテストで確かめます。

## Web の開発

別々の端末で API と Vite を起動します。

```bash
FUNE_GUI_TOKEN=local-dev-token cargo run -p fune-cli -- -C fixtures/demo-6u gui --no-open --port 3000
pnpm -C web dev
```

`http://localhost:5173/?token=local-dev-token` を開きます。Vite は `/api` を `Host` ヘッダーを書き換えずに `fune gui` へ中継します（`changeOrigin: false`）。サーバーは `Origin` と `Host` を照合するので、Host が書き換わると 403 になります。API のポートを変えるときは、Vite の起動時に `FUNE_API` に API の URL を設定します。固定トークンには英数字と `-_.~` を使えます。HTTP クライアントは `Authorization: Bearer local-dev-token` を送ります。

## GUI のエンドツーエンドテスト

```bash
pnpm -C web install --frozen-lockfile
pnpm -C web exec playwright install --with-deps chromium
pnpm -C web e2e
```

テストは GUI と `fune` をビルドし、一時ディレクトリにデモプロジェクトを作り、OS が割り当てたポートで CLI の HTTP サーバーを起動します。CLI が表示した URL を開き、終了時にはサーバーを停止して一時プロジェクトを削除します。
`pnpm -C web e2e --list` はアプリをビルド・起動せずにテストを一覧表示します。

失敗時の HTML レポートは `pnpm -C web exec playwright show-report` で開けます。CI の `e2e` ジョブは `web/`、`crates/`、`.cargo/` 以下、または `Cargo.toml`、`Cargo.lock`、`rust-toolchain.toml` のいずれかに変更があると実行し、失敗時にはレポートとトレースをアップロードします。

## ドキュメントのサイト

`site/`（Astro と Starlight）が `docs/` から、ドキュメントのサイトを作ります。`pnpm -C site install --frozen-lockfile` のあと、
`pnpm -C site dev`（開発）、`pnpm -C site build`（ビルド）、`pnpm -C site lint`、`pnpm -C site check`、`pnpm -C site test` を使います。
内容は `docs/` が唯一の正本で、コピーしません。

目印 `<!-- flow -->` の次の表は、段のカードを横に並べた流れ（入力 → 式 → 出力 → 判定など）として表示します。列が段で、見出しの行が段の名前、各行がその段の項目です。GitHub ではふつうの表のままです。

`mermaid` のフェンスは、サイトをビルドするときに SVG にします。ページに図のためのスクリプトは要りません。色は CSS の変数（`site/src/styles/prose.css` の `.diagram`）で、明るい配色と暗い配色に従います。
描けない図があると、ファイルと行を示してビルドが止まります。ラベルの幅は、サイトの本文の書体の幅の表 `site/src/data/noto-sans-jp.font-table.json` で測ります。
`@fontsource-variable/noto-sans-jp` を更新したら、`site/` で表を作り直します:
`pnpm exec mermaid font-table node_modules/@fontsource-variable/noto-sans-jp/files/noto-sans-jp-latin-wght-normal.woff2 --family "Noto Sans JP Variable" --weight 400,700 -o src/data/noto-sans-jp.font-table.json`。

画面の写真は、`docs/` の目印 `<!-- screenshot: /design/components — 説明 -->` が指します。写真が `site/src/assets/shots/<slug>.png`
（日本語のページは `<slug>.ja.png`）にあれば画像を、無ければ説明の枠を出します。slug は、ルートを小文字にして、英数字以外の連続を `-` にしたものです。
ページの特定の状態を見せるときは、写真に名前を付けます: `<!-- screenshot: /systems/power as missing-inputs — 説明 -->`。
名前（小文字の語を `-` でつなぐ）が付くと、写真は `<slug>--<name>.png` という別のファイルになります。名前の無い目印は、そのままのルートの写真です。

写真を撮るには、GUI と CLI をビルドして（`pnpm -C web build`、`cargo build -p fune-cli`）、`pnpm -C site shots -- --fune target/debug/fune` を実行します（`--fune` の相対パスはリポジトリのルートから読みます）。
デモを一時ディレクトリにコピーし、写真ごとの `fune` コマンドを実行し、`fune gui --no-open` を空いているポートで起動して、
Playwright で 1440×900・2 倍の解像度・ライトテーマの画面を、英語と日本語の両方で撮ります。サーバーとブラウザーは失敗したときも止めます。
読み込み中の表示と `/api/` の通信がなくなるまで待ち、60 秒で落ち着かなければ写真の名前を添えて失敗します。画面に出る一時ディレクトリのパスは置き換えます。
`--only <id>[,<id>]` で一部の写真だけ、`--lang en|ja` で片方の言語だけを撮れます。3000、5173、4321、3471 番のポートは使いません。
写真ごとの撮り方（開くプロジェクト、先に実行するコマンド、行を開く・要素を見える所へ動かす・3D の描画を待つといった操作）は
`site/scripts/shots/scenarios.ts` にあります。名前付きの目印にはシナリオが要り、シナリオには目印が要ります（コマンドが両方を検査します）。
`pnpm install` はブラウザーを入れません（サイトは `playwright-core` を使います）。`pnpm -C site exec playwright-core install chromium` で入れるか、
`--browser <path>`（か環境変数 `CHROMIUM_PATH`）で手元の Chromium を指します。CI では撮りません。

## ブランチとリリース

日々の作業は `develop` に入れます。`main` はリリースしたものを置くブランチです。プルリクエストだけを受け取り、1 つ 1 つがリリースになります。
タグは手で push しません。

| | 週 1 回のリリース | 緊急の修正 |
|---|---|---|
| 版 | マイナー: 0.14.1 → 0.15.0 | パッチ: 0.14.0 → 0.14.1 |
| 時期 | 日曜（日本時間）。変更がなければ出さない | 修正ができしだい |
| 中身 | その日の `develop` をそのまま | その修正だけ |
| ブランチ | `develop` → `main` | `main` から作ったブランチ → `main`、そのあと `main` → `develop` |

緊急の修正にするのは、計算結果が間違っている、設計データが壊れる、ふだんの操作ができない、のどれかに当たるときです。ほかは次の週のリリースに入れます。

できあがっていない機能を待ってリリースを遅らせることはしません。その機能は次の版に入れます。全部そろって初めて役に立つ機能は、途中の状態でマージしません。
版ごとに[マイルストーン](https://github.com/akira-nkjm/iwafune/milestones)（`v0.15.0`）を作り、その版に入れる予定の Issue を割り当てます。リリースのときに開いたままの Issue は、次のマイルストーンに移します。

### リリースノート

`fune` を使う人が気づく変更をするプルリクエストには、小さなファイル `release-notes/next/<Issue の番号>.md` を 1 つ足します（Issue がなければ、短い名前を付けます）。
プルリクエストごとに別のファイルなので、互いに衝突しません。ファイルには次の節のうち必要なものを書き、どの節も箇条書きにします。GitHub Release に載るので英語で書きます。

```markdown
## Upgrading an existing project

- **What changes for a design that already exists**, and what to do about it (#123)

## Highlights

- **A new feature**: what it does (#123)

## Fixed

- What was wrong and no longer is (#123)

## Known limitations

- What does not work yet (#123)
```

`cargo xtask release-notes` は、これらのファイルを `Cargo.toml` の版の `release-notes/X.Y.Z.md` にまとめ、元のファイルを消します。
[release.yml](../../.github/workflows/release.yml) が、その内容を GitHub Release に載せます。その下に、GitHub が作るマージ済みプルリクエストの一覧が続きます。

### 週 1 回のリリースの手順

1. `develop` へのプルリクエストで版を上げます（`Cargo.toml` の `[workspace.package] version` と `web/package.json` の `version` を同じ値にし、
   `Cargo.lock` と、`docs/guide/install.md` とその日本語版の出力例も合わせます）。続けて `cargo xtask release-notes` を実行し、できたファイルを整えます。
   大事な項目を先に置き、前の版の既知の制限のうち、まだ残っているものを書き足します。できたファイルと、消えた元のファイルをコミットします。
   `release-notes/next/` が空のとき（使う人が気づく変更がないとき）は、コマンドが止まります。`release-notes/X.Y.Z.md` を手で作り、`## Highlights` の下にその旨を 1 項目で書きます。
2. `develop` から `main` へのプルリクエストを開きます。release.yml は、版が整合していて、未リリースで、前のリリースより新しいこと、`release-notes/X.Y.Z.md` があって 50000 バイト以下であること、
   `release-notes/next/` にファイルが残っていないことを確かめます。そのあとにマージされた変更で新しいファイルが増えていたら、`develop` から作った新しいブランチでもう一度コマンドを実行します。新しい項目が同じファイルに足されます。
   そのファイルに「変更がない」という項目だけを書いていたときは、その項目を消します。できたファイルと、消えた元のファイルをコミットし、プルリクエストで `develop` に入れます。
3. `main` へのプルリクエストをマージします。release.yml がコンテナイメージを公開し（[image.yml](../../.github/workflows/image.yml)）、バイナリをビルドして、タグ `vX.Y.Z` とその GitHub Release を作ります。
   実行が失敗したら、`version` ジョブが版を確かめ直すように、一部のジョブだけでなく、すべてのジョブをやり直します。
   より新しい版を main にマージした後は、新しい版の実行も失敗していても、古い版の実行をやり直しません。イメージのタグ `latest` が戻ることがあるためです。代わりに、新しい版のリリースを完了させます。
4. プルリクエストで `main` を `develop` に戻し、マイルストーンを閉じて、次のものを作ります。

### 緊急の修正の手順

1. `develop` ではなく `main` からブランチを作ります: `git switch -c hotfix-<Issue の番号>-<短い名前> origin/main`。
2. 修正とそのテスト、`release-notes/next/` のファイル、新しいパッチ版の番号（週 1 回のリリースと同じファイル）を入れます。続けて `cargo xtask release-notes` を実行し、
   前の版の既知の制限のうち、まだ残っているものを書き足して、その結果もコミットします。
   修正がすでに `develop` にあるときは、`git cherry-pick` で取り込みます。
3. `main` へのプルリクエストを開きます。同じ検査が動き、マージするとリリースされます。
4. すぐに `develop` からブランチを作って `main` をマージし、`develop` へのプルリクエストを開きます。次の週のリリースにも修正が入るようにするためです。
   `develop` の版がもう新しくなっていたら、新しいほうの版を残します。`Closes #<Issue の番号>` はこのプルリクエストに書きます。既定のブランチは `develop` なので、`main` へのプルリクエストでは Issue が閉じません。
   修正がもともと `develop` にあったときは、同じ修正が 2 回載らないように、その項目もこのブランチで消します。場所は `release-notes/next/` か、もうまとめてあれば次の版のファイルです。
   ほかの項目は、まだリリースしていないので残します。項目が 1 つも残らないとき、`next/` のファイルは消し、次の版のファイルには、`## Highlights` の下に「変更がない」という項目を 1 つ書きます。

このコマンドと検査が `main` に入るのは 0.15.0 からです。0.14 の緊急の修正では、ノートのファイルとコマンドを省き、公開したあとで GitHub Release にノートを貼ります。

### beta 版

[beta.yml](../../.github/workflows/beta.yml) は、最新の `develop` を macOS（Apple Silicon）向けにビルドし、タグ `beta` の 1 つの prerelease に置きます。ファイルはビルドのたびに置き換わります。入れるときも、あとで更新するときも、同じコマンドを使います。

```bash
(cd "$(mktemp -d)" && curl -fsSLO https://github.com/akira-nkjm/iwafune/releases/download/beta/fune-beta-aarch64-apple-darwin.tar.gz && tar -xzf fune-beta-aarch64-apple-darwin.tar.gz fune-beta && mkdir -p ~/.local/bin && mv fune-beta ~/.local/bin/)
```

プログラムの名前は `fune-beta` なので、入れてある `fune` はそのまま残ります。シェルが見つけられないときは、`~/.local/bin` を `PATH` に加えます。`fune-beta --version` は、ビルド元のコミットを表示します。

- 設計はコピーで試します。beta 版で保存したものを、リリース版の `fune` が読めないことがあります。
- `fune-beta self-update` では更新しません。新しいリリースがあると、リリース版に置き換わります。
