import { describe, expect, it, vi } from "vitest";
import { findElement, fire } from "@/test/elements";
import { InputGroupAddon } from "./input-group";

describe("InputGroupAddon", () => {
  /** 押すと、グループの入力欄（tag の要素。`data-slot="input-group-control"` を持つ）へフォーカスするか */
  function press(tag: string) {
    const focus = vi.fn();
    const control = { tag, slot: "input-group-control", focus };
    // セレクターは、タグ名（カンマ区切り）か data-slot の属性だけを解釈する
    const querySelector = (selector: string) =>
      selector
        .split(",")
        .map((part) => part.trim())
        .some((part) =>
          part.startsWith("[data-slot=")
            ? part.includes(`"${control.slot}"`)
            : part === control.tag,
        )
        ? control
        : null;
    const addon = findElement(InputGroupAddon({}), (p) => p["data-slot"] === "input-group-addon");
    if (!addon) throw new Error("addon がありません");
    fire(addon, "onClick", {
      target: { closest: () => null },
      currentTarget: { parentElement: { querySelector } },
    });
    return focus;
  }

  it("input にフォーカスする", () => {
    expect(press("input")).toHaveBeenCalledTimes(1);
  });

  it("textarea にもフォーカスする", () => {
    expect(press("textarea")).toHaveBeenCalledTimes(1);
  });
});
