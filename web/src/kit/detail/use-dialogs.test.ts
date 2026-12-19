import { beforeEach, describe, expect, it, vi } from "vitest";

// フックを差し替えて「描画」を手で進める（DOM の無い vitest の node 環境用）
const cells = vi.hoisted(() => ({
  state: [] as unknown[],
  refs: [] as { current: unknown }[],
  s: 0,
  r: 0,
}));
vi.mock("react", async (original) => ({
  ...(await original<typeof import("react")>()),
  useState: (initial: unknown) => {
    const i = cells.s++;
    if (!(i in cells.state)) cells.state[i] = initial;
    return [
      cells.state[i],
      (v: unknown) => {
        cells.state[i] = v;
      },
    ];
  },
  useRef: (initial: unknown) => {
    const i = cells.r++;
    cells.refs[i] ??= { current: initial };
    return cells.refs[i];
  },
}));

import { useDialogs } from "./use-dialogs";

/** 1 回の描画 */
function useRendered() {
  cells.s = 0;
  cells.r = 0;
  return useDialogs<"edit" | "remove">();
}

describe("useDialogs", () => {
  beforeEach(() => {
    cells.state = [];
    cells.refs = [];
  });

  it("show で開き、onOpenChange(false) で閉じる", () => {
    useRendered().show("edit");
    const open = useRendered();
    expect(open.current).toBe("edit");
    open.props.onOpenChange(false);
    expect(useRendered().current).toBeNull();
  });

  it("閉じて開き直した後に、前のダイアログの閉じる処理が遅れて届いても、新しいダイアログを閉じない", () => {
    useRendered().show("edit");
    const first = useRendered(); // 最初のダイアログが保持する props（送信完了で onOpenChange(false) を呼ぶ）
    first.props.onOpenChange(false); // 送信中の Cancel
    useRendered().show("edit"); // 同じ編集を開き直す
    expect(useRendered().current).toBe("edit");
    first.props.onOpenChange(false); // 最初の送信が完了した
    expect(useRendered().current).toBe("edit");
  });
});
