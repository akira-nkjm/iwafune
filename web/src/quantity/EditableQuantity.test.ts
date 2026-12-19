import { expect, it } from "vitest";
import { showsInput } from "./EditableQuantity";

it("編集中でも、編集できない状態になったら入力欄を出さない", () => {
  expect(showsInput(true, false)).toBe(true);
  expect(showsInput(true, undefined)).toBe(true);
  expect(showsInput(true, true)).toBe(false);
  expect(showsInput(false, false)).toBe(false);
});
