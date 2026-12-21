import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import type { Op } from "@/api/types";
import { getT } from "@/i18n";
import { OpPreview } from "./OpPreview";

// 置き換える操作が既存のレコードから落とすキーは、API の結果の `removed` をそのまま出す（web で差分を取らない）
const OPS: Op[] = [{ op: "set_case", case: { id: "hot", mode: "NOMINAL" } as never }];

vi.mock("./use-op-check", () => ({
  useOpCheck: () => ({
    pending: false,
    previewError: null,
    result: {
      revision: "r",
      previous_revision: "p",
      dry_run: true,
      changed: [],
      diagnostics: [],
      removed: [{ path: "cases/hot.toml", keys: ["beta", "orbits"] }],
      cli: ["fune case set hot --mode NOMINAL"],
    },
  }),
}));
vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));

describe("OpPreview", () => {
  it("lists the keys the operation removes from an existing record", () => {
    const html = renderToStaticMarkup(<OpPreview ops={OPS} />);
    expect(html).toContain(getT().cli.removedKeys("cases/hot.toml", "beta, orbits"));
    expect(html).toContain("cases/hot.toml");
    expect(html).toContain("beta, orbits");
  });
});

describe("OpPreview: 外で設計が進んだとき", () => {
  const mockCheck = async (revision: "reloading" | "stale") => {
    vi.resetModules();
    vi.doMock("./use-op-check", () => ({
      useOpCheck: () => ({
        pending: revision === "reloading",
        previewError: null,
        revision,
        reload: () => {},
        result: null,
      }),
    }));
    return (await import("./OpPreview")).OpPreview;
  };

  it("読み直している間は中立の文を出し、赤い理由も読み直すボタンも出さない", async () => {
    const Preview = await mockCheck("reloading");
    const html = renderToStaticMarkup(<Preview ops={OPS} />);
    expect(html).toContain(getT().cli.changedElsewhereReloading);
    expect(html).not.toContain("text-neg-ink");
    expect(html).not.toContain(getT().cli.reload);
  });

  it("回復できなかったら理由と読み直すボタンを出す（通常の形も 1 行の形も）", async () => {
    const Preview = await mockCheck("stale");
    for (const compact of [false, true]) {
      const html = renderToStaticMarkup(<Preview ops={OPS} compact={compact} />);
      expect(html).toContain(getT().cli.changedElsewhere);
      expect(html).toContain(`>${getT().cli.reload}</button>`);
    }
  });
});
