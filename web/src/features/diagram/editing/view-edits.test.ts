import { QueryClient } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { keys } from "@/api/keys";
import { fixture } from "@/test/fixture";
import { sendViewEdit, type ViewEdit } from "./view-edits";

describe("配置の編集を送る", () => {
  let qc: QueryClient;
  const edit: ViewEdit = {
    ops: [{ op: "unset_view_edge", view: "electrical", key: "x" }],
    summary: "a",
    revision: "r1",
  };
  beforeEach(() => {
    qc = new QueryClient();
    qc.setQueryData(keys.design, fixture);
  });

  it("続けて送っても、結果はそれぞれの編集に知らせる", async () => {
    const apply = vi
      .fn<(req: unknown) => Promise<unknown>>()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error("conflict"));
    const first = { onDone: vi.fn(), onError: vi.fn() };
    const second = { onDone: vi.fn(), onError: vi.fn() };
    await Promise.all([
      sendViewEdit(qc, apply, { ...edit, ...first }),
      sendViewEdit(qc, apply, { ...edit, ...second }),
    ]);
    expect(apply).toHaveBeenNthCalledWith(1, edit);
    expect(first.onDone.mock.calls).toEqual([[true]]);
    expect(first.onError).not.toHaveBeenCalled();
    expect(second.onDone).not.toHaveBeenCalled();
    expect(second.onError).toHaveBeenCalledTimes(1);
  });

  it("保存のあと設計を読み直せていなければ、そう知らせる", async () => {
    const onDone = vi.fn();
    const apply = async () => {
      // 読み直しに失敗したあとの状態
      const query = qc.getQueryCache().find({ queryKey: keys.design });
      query?.setState({ status: "error", error: new Error("offline"), isInvalidated: true });
    };
    await sendViewEdit(qc, apply, { ...edit, onDone });
    expect(onDone.mock.calls).toEqual([[false]]);
  });
});
