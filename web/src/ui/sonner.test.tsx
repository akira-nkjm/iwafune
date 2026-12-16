import { isValidElement } from "react";
import { describe, expect, it, vi } from "vitest";

const scheme = vi.hoisted(() => ({ current: "dark" as "light" | "dark" }));
vi.mock("@/lib/theme", () => ({ useScheme: () => scheme.current }));

import { Toaster } from "./sonner";

/** Toaster が Sonner に渡す theme（描画せずに要素の props を読む） */
function themeOf(): unknown {
  const node = Toaster({});
  if (!isValidElement<{ theme?: unknown }>(node)) throw new Error("要素ではありません");
  return node.props.theme;
}

describe("Toaster", () => {
  it("アプリの配色（useScheme。<html data-theme> に従う）が暗いとき、通知も暗い配色にする", () => {
    scheme.current = "dark";
    expect(themeOf()).toBe("dark");
  });

  it("明るい配色なら明るい配色", () => {
    scheme.current = "light";
    expect(themeOf()).toBe("light");
  });
});
