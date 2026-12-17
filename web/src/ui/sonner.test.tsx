import { isValidElement } from "react";
import { describe, expect, it, vi } from "vitest";

const scheme = vi.hoisted(() => ({ current: "dark" as "light" | "dark" }));
vi.mock("@/lib/theme", () => ({ useScheme: () => scheme.current }));
// useT は useSyncExternalStore を使うので、描画の外で呼べるよう getT に差し替える
vi.mock("@/i18n", async (original) => {
  const module = await original<typeof import("@/i18n")>();
  return { ...module, useT: () => module.getT() };
});

import { getT } from "@/i18n";
import { Toaster } from "./sonner";

/** Toaster が Sonner に渡す props（描画せずに読む） */
function propsOf(props: Parameters<typeof Toaster>[0] = {}) {
  const node = Toaster(props);
  if (
    !isValidElement<{
      containerAriaLabel?: string;
      toastOptions: { closeButtonAriaLabel?: string; classNames?: Record<string, string> };
    }>(node)
  )
    throw new Error("要素ではありません");
  return node.props;
}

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

describe("Toaster の読み上げ名と toastOptions", () => {
  it("通知領域と閉じるボタンの読み上げ名は辞書から引く（sonner の英語の既定のままにしない）", () => {
    const t = getT().common;
    const props = propsOf();
    expect(props.containerAriaLabel).toBe(t.notifications);
    expect(props.toastOptions.closeButtonAriaLabel).toBe(t.closeNotification);
  });

  it("呼び手の toastOptions で、既定の classNames（cn-toast）を置き換えず、足す", () => {
    const props = propsOf({ toastOptions: { classNames: { description: "whitespace-pre-line" } } });
    expect(props.toastOptions.classNames).toEqual({
      toast: "cn-toast",
      description: "whitespace-pre-line",
    });
  });
});
