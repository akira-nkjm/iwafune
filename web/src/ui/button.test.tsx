import { readFileSync } from "node:fs";
import { isValidElement } from "react";
import { describe, expect, it } from "vitest";
import { Button, buttonVariants } from "./button";

/** Button が返す要素の props（描画せずに読む） */
function propsOf(node: ReturnType<typeof Button>): Record<string, unknown> {
  if (!isValidElement<Record<string, unknown>>(node)) throw new Error("要素ではありません");
  return node.props;
}

describe("Button", () => {
  it("type を渡さなければ button（フォームの中で暗黙の送信を起こさない）", () => {
    expect(propsOf(Button({})).type).toBe("button");
  });

  it("type=submit を明示すれば送信ボタンのまま", () => {
    expect(propsOf(Button({ type: "submit" })).type).toBe("submit");
  });

  it("asChild のときは子（リンクなど）に type を足さない", () => {
    expect(propsOf(Button({ asChild: true })).type).toBeUndefined();
  });
});

describe("buttonVariants の CSS 変数", () => {
  const css = readFileSync(new URL("../styles/index.css", import.meta.url), "utf8");

  it("どの variant も、styles/index.css が定義しているトークンだけを参照する", () => {
    for (const variant of [
      "default",
      "outline",
      "secondary",
      "ghost",
      "destructive",
      "link",
    ] as const) {
      const classes = buttonVariants({ variant });
      for (const [, name] of classes.matchAll(/var\((--[a-z0-9-]+)\)/g)) {
        expect(css, `${variant}: ${name}`).toMatch(new RegExp(`${name}\\s*:`));
      }
    }
  });
});
