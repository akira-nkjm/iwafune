import { describe, expect, it, vi } from "vitest";
import {
  clampTreeWidth,
  DETAIL_WIDTH,
  maxPaneWidth,
  paneColumns,
  REST_MIN,
  readTreeWidth,
  TREE_WIDTH,
  writeTreeWidth,
} from "./tree-width";

function memoryStorage(value: string | null = null) {
  let saved = value;
  return {
    getItem: vi.fn((_key: string) => saved),
    setItem: vi.fn((_key: string, next: string) => {
      saved = next;
    }),
  };
}

describe("tree width", () => {
  it("clamps drags and saved widths to the explorer range", () => {
    expect(clampTreeWidth(350)).toBe(350);
    expect(clampTreeWidth(20)).toBe(TREE_WIDTH.min);
    expect(clampTreeWidth(2000)).toBe(TREE_WIDTH.max);
    expect(clampTreeWidth(Number.NaN)).toBe(TREE_WIDTH.initial);
    expect(clampTreeWidth(Number.POSITIVE_INFINITY)).toBe(TREE_WIDTH.initial);
  });
  it.each([null, "", "  ", "not a width", "NaN", "Infinity"])(
    "uses the default for missing or malformed storage: %s",
    (value) => {
      expect(readTreeWidth(() => memoryStorage(value))).toBe(TREE_WIDTH.initial);
    },
  );
  it("restores and clamps numeric saved values", () => {
    expect(readTreeWidth(() => memoryStorage("370"))).toBe(370);
    expect(readTreeWidth(() => memoryStorage("-1"))).toBe(TREE_WIDTH.min);
    expect(readTreeWidth(() => memoryStorage("999"))).toBe(TREE_WIDTH.max);
  });
  it("round trips both pages through the same storage key", () => {
    const storage = memoryStorage();
    writeTreeWidth(360, () => storage);
    expect(readTreeWidth(() => storage)).toBe(360);
    expect(storage.setItem.mock.calls[0]?.[0]).toBe(storage.getItem.mock.calls[0]?.[0]);
    writeTreeWidth(900, () => storage);
    expect(readTreeWidth(() => storage)).toBe(TREE_WIDTH.max);
  });
  it("tolerates unavailable window and a denied localStorage getter", () => {
    expect(readTreeWidth()).toBe(TREE_WIDTH.initial);
    expect(() => writeTreeWidth(350)).not.toThrow();
    const denied = () => {
      throw new Error("storage blocked");
    };
    expect(readTreeWidth(denied)).toBe(TREE_WIDTH.initial);
    expect(() => writeTreeWidth(350, denied)).not.toThrow();
  });
  it("tolerates reads and quota-limited writes throwing", () => {
    const storage = {
      getItem: () => {
        throw new Error("read denied");
      },
      setItem: () => {
        throw new Error("quota exceeded");
      },
    };
    expect(readTreeWidth(() => storage)).toBe(TREE_WIDTH.initial);
    expect(() => writeTreeWidth(350, () => storage)).not.toThrow();
  });
});

describe("paneColumns", () => {
  it("幅を決める欄の隣の欄には、潰れない最小の幅を持たせる（狭いコンテンツ幅で 0 や数 px にしない）", () => {
    expect(paneColumns("list", 350)).toBe(`350px 6px minmax(${REST_MIN.detail}px, 1fr)`);
    expect(paneColumns("detail", 560)).toBe(`minmax(${REST_MIN.list}px, 1fr) 6px 560px`);
    expect(REST_MIN.list).toBeGreaterThan(0);
    expect(REST_MIN.detail).toBeGreaterThan(0);
  });

  it("詳細が無いときの一覧だけの配置は全幅", () => {
    expect(paneColumns("detail", 560, true)).toBe("minmax(0, 1fr)");
  });
});

describe("detail width", () => {
  it("has no upper limit of its own", () => {
    expect(clampTreeWidth(2000, DETAIL_WIDTH)).toBe(2000);
    expect(clampTreeWidth(10, DETAIL_WIDTH)).toBe(DETAIL_WIDTH.min);
    expect(readTreeWidth(() => memoryStorage("1800"), DETAIL_WIDTH)).toBe(1800);
  });
  it("is limited by the container minus the other pane's minimum and the separator", () => {
    expect(maxPaneWidth(DETAIL_WIDTH, "detail", 2000)).toBe(2000 - REST_MIN.list - 6);
    expect(maxPaneWidth(DETAIL_WIDTH, "detail", 500)).toBe(DETAIL_WIDTH.min);
    expect(maxPaneWidth(DETAIL_WIDTH, "detail", 0)).toBe(DETAIL_WIDTH.initial);
  });
  it("keeps the finite limit of the tree list", () => {
    expect(maxPaneWidth(TREE_WIDTH, "list", 3000)).toBe(TREE_WIDTH.max);
  });
});
