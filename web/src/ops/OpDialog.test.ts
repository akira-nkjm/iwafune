import { describe, expect, it } from "vitest";
import { openWhileApplying } from "./OpDialog";

describe("openWhileApplying（送信中はダイアログを閉じさせない）", () => {
  it("送信中は閉じる要求を無視する（閉じて編集に戻ると、確定する変更と食い違う）", () => {
    expect(openWhileApplying(true, false)).toBe(true);
  });
  it("送信中でなければ要求どおり", () => {
    expect(openWhileApplying(false, false)).toBe(false);
    expect(openWhileApplying(false, true)).toBe(true);
    expect(openWhileApplying(true, true)).toBe(true);
  });
});
