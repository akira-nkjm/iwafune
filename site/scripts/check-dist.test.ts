import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { BASE, SITE_ORIGIN } from "../src/lib/site.ts";
import { checkDist, extractCssRefs, extractRefs, failedFormulas } from "./check-dist.ts";

describe("extractRefs", () => {
  it("リンクと資源を分けて集める", () => {
    const html = `<link rel="stylesheet" href="/iwafune/a.css"><link rel="canonical" href="https://x/y/">
      <script src="/iwafune/a.js"></script><script>var u="https://evil/";</script>
      <a href="/iwafune/guide/">g</a><img src="/iwafune/i.png" srcset="/iwafune/i1.webp 1x, /iwafune/i2.webp 2x">`;
    const refs = extractRefs(html);
    expect(refs).toContainEqual({ kind: "resource", url: "/iwafune/a.css" });
    expect(refs).toContainEqual({ kind: "meta", url: "https://x/y/" });
    expect(refs).toContainEqual({ kind: "resource", url: "/iwafune/a.js" });
    expect(refs).toContainEqual({ kind: "a", url: "/iwafune/guide/" });
    expect(refs).toContainEqual({ kind: "resource", url: "/iwafune/i2.webp" });
    expect(refs.some((r) => r.url.includes("evil"))).toBe(false);
  });
});

describe("extractCssRefs", () => {
  it("url() と @import を集め、data: は除く", () => {
    const css =
      '@import "a.css"; .x{background:url(data:image/png;base64,AA)} @font-face{src:url("f.woff2")}';
    expect(extractCssRefs(css)).toEqual(["f.woff2", "a.css"]);
  });
});

describe("failedFormulas", () => {
  it("描けなかった数式を数える", () => {
    expect(failedFormulas('<p><span class="katex">x</span></p>')).toBe(0);
    expect(
      failedFormulas(
        '<span class="katex-error" title="e">a</span><span class="katex-error">b</span>',
      ),
    ).toBe(2);
  });
});

describe("checkDist", () => {
  let work: string;
  let dist: string;

  beforeEach(() => {
    work = fs.mkdtempSync(path.join(import.meta.dirname, "../.dist fixture-"));
    dist = path.join(work, "dist");
    fs.mkdirSync(path.join(dist, "pagefind"), { recursive: true });
    fs.mkdirSync(path.join(dist, "assets"));
    fs.writeFileSync(path.join(dist, "pagefind/pagefind-entry.json"), "{}");
    fs.writeFileSync(path.join(dist, "font.woff2"), "");
    fs.writeFileSync(path.join(work, "outside.woff2"), "");
  });

  afterEach(() => fs.rmSync(work, { recursive: true, force: true }));

  it("style 要素と style 属性の外部資源を検出する", () => {
    fs.writeFileSync(
      path.join(dist, "index.html"),
      '<style>@import "https://example.test/a.css";</style>' +
        '<div style="background:url(https://example.test/b.png)"></div>',
    );
    const { problems } = checkDist(dist);
    expect(problems).toHaveLength(2);
    expect(problems.join("\n")).toContain("https://example.test/a.css");
    expect(problems.join("\n")).toContain("https://example.test/b.png");
  });

  it("改行を含む style 属性と、引用符の中に > がある属性の後の style 属性も検査する", () => {
    fs.writeFileSync(
      path.join(dist, "index.html"),
      '<div style="background:\n url(https://example.test/a.png)"></div>' +
        '<div data-label=">" style="background:url(https://example.test/b.png)"></div>' +
        '<div style="background:url(https://example.test/c.png)"></div>',
    );
    const text = checkDist(dist).problems.join("\n");
    for (const name of ["a", "b", "c"]) expect(text).toContain(`https://example.test/${name}.png`);
  });

  it("CSS の URL の復号に失敗しても、問題として記録して検査を続ける", () => {
    fs.writeFileSync(path.join(dist, "font%.woff2"), "");
    const problems = checkCss(`${BASE}/bad%ZZ.woff2`);
    expect(problems.join("\n")).toContain("bad%ZZ.woff2");
    expect(checkCss(`${BASE}/font%25.woff2`)).toEqual([]);
  });

  function checkCss(url: string): string[] {
    fs.writeFileSync(path.join(dist, "assets", "theme.css"), `a{background:url(${url})}`);
    return checkDist(dist).problems;
  }

  it("CSS が参照するファイルが無ければ、同名の .html や index.html があっても存在しないとする", () => {
    // https://github.com/akira-nkjm/iwafune/pull/699#pullrequestreview-6373238302
    fs.writeFileSync(path.join(dist, "assets", "missing.html"), "");
    fs.mkdirSync(path.join(dist, "assets", "dir"));
    fs.writeFileSync(path.join(dist, "assets", "dir", "index.html"), "");
    expect(checkCss("missing")).toHaveLength(1);
    expect(checkCss("dir")).toHaveLength(1);
    expect(checkCss("dir/")).toHaveLength(1);
    expect(checkCss(`${BASE}/font.woff2`)).toEqual([]);
  });

  it("CSS の同一オリジンの URL を許可する", () => {
    expect(checkCss(`${SITE_ORIGIN}${BASE}/font.woff2`)).toEqual([]);
  });

  it("CSS の BASE 外の絶対パスを拒む", () => {
    expect(checkCss("/outside/font.woff2")).toHaveLength(1);
  });

  it("CSS の dist 外に出る相対パスを拒む", () => {
    expect(checkCss("../../outside.woff2")).toHaveLength(1);
  });

  it("空白を含むスクリプトパスでも検査を実行する", () => {
    const original = path.join(import.meta.dirname, "check-dist.ts");
    // scripts/ には置かない（並行する no-hardcoded-colors.test.ts が列挙し、読む前に消えると落ちる）。
    // work は名前に空白を含み、site/ の直下なので、相対の import（../src/lib/site.ts）もそのまま解決できる。
    const script = path.join(work, "check-dist.ts");
    fs.copyFileSync(original, script);
    fs.writeFileSync(path.join(dist, "index.html"), '<img src="/iwafune/missing.png">');
    const result = spawnSync(process.execPath, [script, dist], { encoding: "utf-8" });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain("missing target");
  });
});
