import { describe, expect, it } from "vitest";
import { findMarkers, parseMarker, shotFileName, shotId, shotSlug } from "./shots.ts";

describe("shotSlug", () => {
  it("ルートをファイル名の元にする", () => {
    expect(shotSlug("/")).toBe("home");
    expect(shotSlug("/design/components")).toBe("design-components");
    expect(shotSlug("/Design/Power_Budget/?tab=x#y")).toBe("design-power-budget");
  });
  it("言語で拡張子の前が変わる", () => {
    expect(shotFileName("/overview", "en")).toBe("overview.png");
    expect(shotFileName("/overview", "ja")).toBe("overview.ja.png");
  });
});

describe("parseMarker / findMarkers", () => {
  it("ルートと説明を読む", () => {
    expect(parseMarker(" screenshot: /overview — The overview page ")).toEqual({
      route: "/overview",
      description: "The overview page",
    });
    expect(parseMarker("screenshot: /a - plain hyphen")?.description).toBe("plain hyphen");
    expect(parseMarker("TODO later")).toBeNull();
    expect(parseMarker("screenshot: <route> — placeholder text")).toBeNull();
  });
  it("名前付きの目印を読む", () => {
    expect(parseMarker("screenshot: /systems/power as missing-inputs — The list")).toEqual({
      route: "/systems/power",
      name: "missing-inputs",
      description: "The list",
    });
    // 説明の中の " as " は名前にしない。
    expect(parseMarker("screenshot: /a — shown as a table")).toEqual({
      route: "/a",
      description: "shown as a table",
    });
  });
  it("名前があると別の画像になる", () => {
    expect(shotId("/systems/power", "missing-inputs")).toBe("systems-power--missing-inputs");
    expect(shotFileName("/", "ja", "mass-over")).toBe("home--mass-over.ja.png");
    expect(shotFileName("/", "en")).toBe("home.png");
  });
  it("コードブロックの中は読まない", () => {
    const md = "<!-- screenshot: /a — A -->\n```md\n<!-- screenshot: /b — B -->\n```\n";
    expect(findMarkers(md).map((m) => m.route)).toEqual(["/a"]);
    expect(findMarkers("例: `<!-- screenshot: /x — X -->` と書く")).toEqual([]);
  });
  it("行内のコードやエスケープの `<!--` ではコメントを始めない", () => {
    const md =
      "`<!--`\n```\n<!-- screenshot: /hidden — Inside code -->\n```\n<!-- screenshot: /visible — Outside code -->\n";
    expect(findMarkers(md).map((m) => m.route)).toEqual(["/visible"]);
    const esc = "\\<!--\n```\n<!-- screenshot: /hidden — H -->\n```\n<!-- screenshot: /v — V -->\n";
    expect(findMarkers(esc).map((m) => m.route)).toEqual(["/v"]);
  });
  it("バックスラッシュが偶数個なら、それらが互いをエスケープするので `<!--` はコメントの開始", () => {
    // https://github.com/akira-nkjm/iwafune/pull/699#discussion_r4948153864
    const two = "text \\\\<!-- screenshot: /design/x — 説明 -->\n";
    expect(findMarkers(two).map((m) => m.route)).toEqual(["/design/x"]);
    const three = "text \\\\\\<!-- screenshot: /design/y — 説明 -->\n";
    expect(findMarkers(three)).toEqual([]);
  });
  it("リスト項目の中で閉じていないフェンスは、リストの終わりで閉じる（Markdown のビルドと同じ範囲）", () => {
    // https://github.com/akira-nkjm/iwafune/pull/699#pullrequestreview-6374059653
    const md = "- 項目\n  ```\n  code\n\n<!-- screenshot: /after — A -->\n";
    expect(findMarkers(md).map((m) => m.route)).toEqual(["/after"]);
    const inside =
      "- 項目\n  ```\n  <!-- screenshot: /in — I -->\n  ```\n<!-- screenshot: /out — O -->\n";
    expect(findMarkers(inside).map((m) => m.route)).toEqual(["/out"]);
    const top = "```\n<!-- screenshot: /in — I -->\n\n<!-- screenshot: /still-in — S -->\n";
    expect(findMarkers(top)).toEqual([]);
  });
});
