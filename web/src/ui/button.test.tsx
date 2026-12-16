import { isValidElement } from "react";
import { describe, expect, it } from "vitest";
import { Button } from "./button";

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
