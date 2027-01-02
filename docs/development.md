# Developing iwafune

This page is for people who build or change iwafune itself. For using it, see the [README](../README.md).
The rules for contributions (structure, coding conventions, workflow) are in [CONTRIBUTING.md](../CONTRIBUTING.md); this page does not repeat them.

## Building from source

Requirements: Rust 1.101 or later (edition 2024), Node.js 24 or later, pnpm.

```bash
pnpm -C web install && pnpm -C web build                       # build the GUI (the fune binary embeds web/dist when it is compiled)
cargo run -p fune-cli -- -C fixtures/demo-6u gui                # open the GUI on the demo 6U satellite
cargo run -p fune-cli -- -C fixtures/demo-6u part ls            # list parts from the CLI
cargo run -p fune-cli -- -C fixtures/demo-6u analyze power.energy_balance
```

## Repository layout

| Path | Contents |
|---|---|
| `crates/lib/units` (`sat-units`) | Units, dimensions and typed quantities |
| `crates/lib/astro` (`sat-astro`) | Math, integrators, time, orbits, ephemerides, eclipses, Earth models, attitude laws, radiation belts and shielding |
| `crates/lib/checkkey` (`sat-checkkey`) | The key format of analysis checks, shared by the analyses and the model |
| `crates/lib/analysis` (`sat-analysis`) | Subsystem analyses with typed SI inputs and outputs; no knowledge of the design model |
| `crates/app/model` (`fune-model`) | Design data types, built-in vocabulary, resolution and validation |
| `crates/app/store` (`fune-store`) | Reading and writing the TOML directory, revisions, locking |
| `crates/app/ops` (`fune-ops`) | `Op`, the single entry point for edits: plan, apply, and conversion to CLI commands |
| `crates/app/projection` (`fune-projection`) | Resolved design → analysis inputs, with a list of missing inputs |
| `crates/app/service` (`fune-service`) | Every function the CLI and the HTTP API call, plus their types (exported to TypeScript) |
| `crates/app/server` (`fune-server`) | HTTP API (axum) and the embedded GUI |
| `crates/app/report` (`fune-report`) | Report export: the data model of tables and figures, the SVG charts and the Typst module |
| `crates/app/cli` (`fune-cli`) | The `fune` command |
| `crates/xtask` (`xtask`) | `cargo xtask check`: the architecture rules |
| `web/` | GUI (React, TypeScript) |
| `fixtures/demo-6u` | Demo 6U satellite |
| `docs/` | User guide (`guide/`), analyses (`analyses/`), data model, architecture and registry, report export, trapped-radiation data, roadmap; Japanese editions in `ja/` |
| `site/` | Documentation site (Astro, Starlight) that renders `docs/` |

`crates/lib/*` never depend on `crates/app/*`. `cargo xtask check` enforces the dependency direction and the
"one capability, one place" rules recorded in [architecture/registry.md](architecture/registry.md).
Every edit is an `Op`, and the CLI and the HTTP API call the same service functions; a parity test checks that the same edit
made through either writes byte-identical files. The overall design is in [architecture.md](architecture.md).

## Development commands

```bash
cargo xtask check                              # dependency and registry rules
cargo test --workspace
cargo clippy --all-targets -- -D warnings
pnpm -C web lint && pnpm -C web typecheck && pnpm -C web test
cargo test -p fune-service export_ts           # regenerate web/src/api/gen after changing API types
```

The integration tests of `fune-cli`, `fune-service` and `fune-ops` are built as one test program per crate: `tests/it/main.rs` lists
the test files next to it as modules, so the crate is linked once and its tests run in parallel. Add a test file under `tests/it/` and
add its `mod` line to `main.rs`. Run one file with `cargo test -p fune-cli --test it parity_text::`. Tests in one program share the
process, so a test must not change process-wide state (environment variables, the current directory, datasets registered once);
a test that has to, such as the ones that load the fetched radiation data, stays a file of its own directly under `tests/`.

Some tests of the trapped-radiation and shielding calculations need the files of `fune data fetch radiation`. Without the files they
print `SKIPPED` and pass. To run them, fetch the data into a directory and name it in `IWAFUNE_DATA_DIR`:

```bash
export IWAFUNE_DATA_DIR=/tmp/iwafune-data
cargo run -p fune-cli -- data fetch radiation                      # needs gh
IWAFUNE_REQUIRE_RADIATION_DATA=1 cargo test --workspace            # a test that does not find its file fails instead of skipping
```

The CI `rust` job runs the tests this way.

The tests that run a user's own Python analysis need [uv](https://docs.astral.sh/uv/). Without it they print `SKIPPED` and pass; when `CI` is set, as in the CI job, they fail instead.

## Web development

Start the API and Vite in separate terminals.

```bash
FUNE_GUI_TOKEN=local-dev-token cargo run -p fune-cli -- -C fixtures/demo-6u gui --no-open --port 3000
pnpm -C web dev
```

Open `http://localhost:5173/?token=local-dev-token`. Vite proxies `/api` to `fune gui` without rewriting the `Host` header (`changeOrigin: false`); the server compares `Origin` with `Host`, so a rewritten Host would get a 403. If you change the API port, set `FUNE_API` to the API server URL when starting Vite. A fixed token can contain ASCII letters, digits and `-_.~`. HTTP clients send `Authorization: Bearer local-dev-token`.

## GUI end-to-end tests

```bash
pnpm -C web install --frozen-lockfile
pnpm -C web exec playwright install --with-deps chromium
pnpm -C web e2e
```

The suite builds the GUI and `fune`, initializes a temporary demo project, and starts the CLI's HTTP server on an OS-assigned port. It opens the URL printed by the CLI and removes the temporary project after stopping the server.
`pnpm -C web e2e --list` lists the tests without building or starting the application.

When a test fails, open the HTML report with `pnpm -C web exec playwright show-report`. The CI `e2e` job runs when files under `web/`, `crates/` or `.cargo/`, `Cargo.toml`, `Cargo.lock` or `rust-toolchain.toml` change and uploads the report and traces on failure.

## Documentation site

The site at <https://akira-nkjm.github.io/iwafune/> is built from `docs/` by `site/` (Astro with Starlight). It is a separate pnpm project
(Node 24 or later); the content is never copied, so editing a Markdown file in `docs/` is all it takes to change a page.

```bash
pnpm -C site install --frozen-lockfile
pnpm -C site dev                  # http://localhost:4321/iwafune/ (reads docs/ live)
pnpm -C site build                # static site in site/dist
pnpm -C site check                # astro check (types)
pnpm -C site lint && pnpm -C site test
pnpm -C site check:dist           # after a build: links under /iwafune/, anchors, no external resources, search index
```

How `docs/` maps to routes:

- `docs/guide/install.md` is `/guide/install/`, `docs/guide/index.md` is `/guide/`, `docs/ja/guide/install.md` is `/ja/guide/install/`.
  English is the root locale; a page without a Japanese edition is shown in English under `/ja/` with Starlight's notice.
- A page has no front matter. The first `# H1` is the title (and is removed from the body), the first paragraph after it is the description.
- Relative links between `.md` files become site routes (with their `#anchor`). Relative links that leave `docs/`
  (`../../crates/…`) become links to the file on GitHub (`main`). Images are served from `/docs-files/…`.
- Math is GitHub style: `$…$`, `$$…$$` and a `math` fence (KaTeX). A `mermaid` fence becomes an SVG when the site is built, so the page needs no
  script for it; its colours are CSS variables (`.diagram` in `site/src/styles/prose.css`) that follow the light and dark theme. A diagram that cannot be drawn stops the build with
  its file and line. Labels are measured with the widths of the site's text font in `site/src/data/noto-sans-jp.font-table.json`; after an update of `@fontsource-variable/noto-sans-jp`, make it again in `site/`:
  `pnpm exec mermaid font-table node_modules/@fontsource-variable/noto-sans-jp/files/noto-sans-jp-latin-wght-normal.woff2 --family "Noto Sans JP Variable" --weight 400,700 -o src/data/noto-sans-jp.font-table.json`.
  `> [!NOTE]` style alerts become asides.
- A table that follows the marker `<!-- flow -->` is shown as a row of step cards (for example inputs → equations → outputs → checks):
  each column is a step, the header row names the steps and the rows are the items of each step. On GitHub it stays a plain table.
- A screenshot placeholder `<!-- screenshot: /design/components — description -->` shows the description in a frame. If
  `site/src/assets/shots/<slug>.png` exists (`<slug>.ja.png` for Japanese pages), the image is shown instead.
  The slug is the route in lower case with every run of characters other than letters and digits replaced by `-`
  (`/design/power/budget` is `design-power-budget`, `/` is `home`).
  To show a particular state of a page, name the shot: `<!-- screenshot: /systems/power as missing-inputs — description -->`.
  The name (lower-case words joined by `-`) gives the image its own file, `<slug>--<name>.png` (`systems-power--missing-inputs.png`);
  a placeholder without a name keeps showing the plain route.
- The sidebar lists the pages that exist, in a fixed order (`site/src/lib/sidebar.ts`); a page that is not listed there is still built.
- The landing page (`/`, `/ja/`) and the documentation entry (`/docs/`, `/ja/docs/`) are Astro components with English and Japanese copy in `site/src/i18n/landing.ts`.
- Colours, fonts and sizes are only in `site/src/styles/tokens.css`.

To capture the screenshots, build the GUI and the CLI (`pnpm -C web build`, then `cargo build -p fune-cli`) and run
`pnpm -C site shots -- --fune target/debug/fune` (a relative `--fune` path is read from the repository root). The command is self-contained: it copies `fixtures/demo-6u` to a temporary
directory, runs the shot's `fune` commands on the copy, starts `fune gui --no-open` on a free port, drives headless Chromium with
Playwright at 1440 x 900 at 2x in the light theme, takes English and Japanese images (the GUI language is stored in the browser as
`iwafune.lang`), and always stops the server and the browser, also on failure. It waits until the skeletons and busy indicators are
gone and no `/api/` call is pending; a page that does not settle within 60 seconds is an error that names the shot. Paths of the
temporary project are replaced in the picture. `--only <id>[,<id>]` captures some shots, `--lang en|ja` one language.
The ports 3000, 5173, 4321 and 3471 are never used.

How each shot is reached is in `site/scripts/shots/scenarios.ts`, keyed by the shot id (the slug, or `<slug>--<name>`): the project
to open (the demo, a fresh `fune init` project, or the project that the commands in `docs/guide/first-satellite.md` build), the
`fune` commands to run first, and Playwright steps (open a row, scroll an element into view, wait for the 3D canvas). A shot without
a scenario just opens the route. A named placeholder needs a scenario, and a scenario needs a placeholder; the command checks both.
Playwright's browser is not installed by `pnpm install` (the site uses `playwright-core`): install one with
`pnpm -C site exec playwright-core install chromium`, or pass an existing Chromium with `--browser <path>` (or `CHROMIUM_PATH`).
The capture is not run in CI.

Pull requests that change `site/` or `docs/` run the `site` job of CI. Pushes to `main` publish the site with `.github/workflows/pages.yml`
(Pages must be set to "GitHub Actions" in the repository settings).

CI runs the architecture check, the Rust checks (format, clippy, tests including the parity tests and the generated-types check) and the web checks (lint, typecheck, test, build). On pushes to `develop` and `main` it also builds the release binary and smoke-tests the CLI and the HTTP server.

## Branches and releases

Daily work goes to `develop`. `main` holds what has been released: it only receives pull requests, and each one is a release.
Tags are not pushed by hand.

| | Weekly release | Hotfix |
|---|---|---|
| Version | Minor: 0.14.1 → 0.15.0 | Patch: 0.14.0 → 0.14.1 |
| When | Sundays (Japan time); skipped when nothing has changed | As soon as the fix is ready |
| Contents | `develop` as it is that day | Only the fix |
| Branch | `develop` → `main` | A branch made from `main` → `main`, then `main` → `develop` |

A hotfix is for a wrong calculation result, damaged design data, or an everyday operation that cannot be done. Anything else waits for the next weekly release.

A feature that is not ready does not hold a release back: it goes into the next one. A feature that is useful only when it is complete is not merged half done.
Each version has a [milestone](https://github.com/akira-nkjm/iwafune/milestones) (`v0.15.0`) with the issues planned for it. At a release, issues that are still open move to the next milestone.

### Release notes

A pull request that changes something a user of `fune` notices adds one small file, `release-notes/next/<issue number>.md` (without an issue, any short name).
Every pull request has its own file, so they do not conflict with each other. The file has one or more of these sections, each a list:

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

`cargo xtask release-notes` collects these files into `release-notes/X.Y.Z.md`, for the version in `Cargo.toml`, and deletes them.
[release.yml](../.github/workflows/release.yml) puts that file on the GitHub Release, above GitHub's list of merged pull requests.

### Weekly release

1. In a pull request to `develop`, set the version (`[workspace.package] version` in `Cargo.toml` and `version` in `web/package.json`, to the same value;
   also `Cargo.lock` and the example output in `docs/guide/install.md` and its Japanese edition), run `cargo xtask release-notes`, and edit the result:
   put the important items first, and carry over the known limitations of the previous version that still hold. Commit the new file and the deleted ones.
   When `release-notes/next/` is empty (nothing that users notice has changed), the command stops; write `release-notes/X.Y.Z.md` by hand, with one item that says so under `## Highlights`.
2. Open a pull request from `develop` to `main`. release.yml checks that the version is consistent, not released yet and newer than the last release, that `release-notes/X.Y.Z.md` exists and has at most 50000 bytes,
   and that no file is left in `release-notes/next/`. If changes merged in the meantime left new files there, run the command again on a new branch from `develop`: it adds the new items to the same file.
   If that file only said that nothing has changed, delete that item. Commit the changed file and the deleted ones, and merge it into `develop` with a pull request.
3. Merge the pull request to `main`. release.yml publishes the container image ([image.yml](../.github/workflows/image.yml)), builds the binaries, and creates the tag `vX.Y.Z` and its GitHub Release.
   If the run fails, start all its jobs again, not only some, so that the `version` job checks the version again.
   Never start the run of an older version again once a newer version has been merged into main, even if the newer run also failed: it can move the image tag `latest` back. Complete the newer version instead.
4. Merge `main` back into `develop` with a pull request, close the milestone, and create the next one.

### Hotfix

1. Make a branch from `main`, not from `develop`: `git switch -c hotfix-<issue number>-<short-name> origin/main`.
2. Add the fix and its test, the note in `release-notes/next/`, and the new patch version (the same files as in the weekly release). Then run `cargo xtask release-notes`,
   carry over the known limitations of the previous version that still hold, and commit the result too.
   If the fix is already on `develop`, take it with `git cherry-pick`.
3. Open a pull request to `main`. The same checks run, and merging it publishes the release.
4. Right away, make a branch from `develop`, merge `main` into it, and open a pull request to `develop`, so the next weekly release contains the fix.
   When `develop` already has a newer version, keep the newer one. Put `Closes #<issue number>` in this pull request: one to `main` does not close an issue, because `develop` is the default branch.
   If the fix was already on `develop`, also delete its item on this branch, so it is not announced twice: in `release-notes/next/`, or in the next version's file if it has been collected.
   Keep the other items, which have not been released yet. When no item is left, delete the file in `next/`; in the next version's file, write one item under `## Highlights` that says nothing has changed.

`main` has the command and the checks from 0.15.0. A hotfix of 0.14 leaves out the note file and the command; paste its notes into the GitHub Release after it is published.

### Beta build

[beta.yml](../.github/workflows/beta.yml) builds the newest `develop` for macOS (Apple Silicon) and puts it on one prerelease, tag `beta`, whose file is replaced on every build. Install it, and update it later, with the same command:

```bash
(cd "$(mktemp -d)" && curl -fsSLO https://github.com/akira-nkjm/iwafune/releases/download/beta/fune-beta-aarch64-apple-darwin.tar.gz && tar -xzf fune-beta-aarch64-apple-darwin.tar.gz fune-beta && mkdir -p ~/.local/bin && mv fune-beta ~/.local/bin/)
```

The program is named `fune-beta`, so an installed `fune` stays as it is. If the shell does not find it, add `~/.local/bin` to your `PATH`. `fune-beta --version` shows the commit it was built from.

- Try it on a copy of a design. A released `fune` may not read what a beta build saves.
- Do not update it with `fune-beta self-update`: that replaces it with a release once a newer one exists.
