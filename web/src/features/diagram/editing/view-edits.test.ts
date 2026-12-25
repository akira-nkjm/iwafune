import { QueryClient } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { keys } from "@/api/keys";
import type { OpsRequest } from "@/api/ops";
import type { DesignView } from "@/api/types";
import { fixture } from "@/test/fixture";
import { enqueueViewEdit, type ViewOp } from "./view-edits";

const at = (revision: string): DesignView => ({
  ...fixture,
  project: { ...fixture.project, revision },
});
const op = (key: string): ViewOp => ({ op: "unset_view_edge", view: "electrical", key });

describe("配置の編集を順に送る", () => {
  let qc: QueryClient;
  beforeEach(() => {
    qc = new QueryClient();
    qc.setQueryData(keys.design, at("r1"));
  });

  it("前の編集が済んで読み直した設計から Op を作り、その revision を付ける", async () => {
    const sent: OpsRequest[] = [];
    const apply = async (req: OpsRequest) => {
      sent.push(req);
      await Promise.resolve();
      qc.setQueryData(keys.design, at(`r${sent.length + 1}`));
    };
    const build = (d: DesignView | undefined) => [op(d?.project.revision ?? "none")];
    const done = vi.fn();
    void enqueueViewEdit(qc, apply, { build, summary: "a", onDone: done });
    await enqueueViewEdit(qc, apply, { build, summary: "b", onDone: done });
    expect(sent.map((r) => [r.summary, r.revision, r.ops])).toEqual([
      ["a", "r1", [op("r1")]],
      ["b", "r2", [op("r2")]],
    ]);
    expect(done.mock.calls).toEqual([[true], [true]]);
  });

  it("失敗は、その編集だけに知らせ、次の編集は送る", async () => {
    const apply = vi
      .fn<(req: OpsRequest) => Promise<unknown>>()
      .mockRejectedValueOnce(new Error("conflict"))
      .mockResolvedValue(undefined);
    const [first, second] = [vi.fn(), vi.fn()];
    const build = () => [op("x")];
    void enqueueViewEdit(qc, apply, { build, summary: "a", onError: first });
    await enqueueViewEdit(qc, apply, { build, summary: "b", onError: second });
    expect(first).toHaveBeenCalledTimes(1);
    expect(second).not.toHaveBeenCalled();
    expect(apply).toHaveBeenCalledTimes(2);
  });

  it("保存のあと設計を読み直せていなければ、そう知らせる。Op が無ければ送らない", async () => {
    const done = vi.fn();
    const apply = vi.fn(async () => {
      // 読み直しに失敗したあとの状態
      const query = qc.getQueryCache().find({ queryKey: keys.design });
      query?.setState({ status: "error", error: new Error("offline"), isInvalidated: true });
    });
    await enqueueViewEdit(qc, apply, { build: () => [op("x")], summary: "a", onDone: done });
    expect(done).toHaveBeenLastCalledWith(false);
    await enqueueViewEdit(qc, apply, { build: () => [], summary: "b" });
    expect(apply).toHaveBeenCalledTimes(1);
  });
});
