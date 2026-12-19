import { describe, expect, it, vi } from "vitest";
import { guardOpenChange } from "./OpDialog";

describe("guardOpenChange（送信中はダイアログを閉じさせない）", () => {
  it("送信中は閉じる要求を親へ渡さない（閉じて編集に戻ると、確定する変更と食い違う）", () => {
    const parent = vi.fn();
    guardOpenChange(true, parent)(false);
    expect(parent).not.toHaveBeenCalled();
  });
  it("送信中でなければ、閉じる要求（Escape・外側のクリック・閉じるボタン）を親へ渡す", () => {
    const parent = vi.fn();
    guardOpenChange(false, parent)(false);
    expect(parent).toHaveBeenCalledExactlyOnceWith(false);
  });
  it("開く要求は常に渡す", () => {
    for (const applying of [true, false]) {
      const parent = vi.fn();
      guardOpenChange(applying, parent)(true);
      expect(parent).toHaveBeenCalledExactlyOnceWith(true);
    }
  });
});
