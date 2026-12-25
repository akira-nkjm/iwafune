import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "./client";
import { keys } from "./keys";
import { dryRunOptions } from "./ops";
import type { Op } from "./types";

// 模擬のサーバー: 設計は外で r2 に進んでいる。画面が持つのは r1。`stuck` なら読み直しても r1 のまま
const server = {
  revision: 2,
  stuck: false,
  dup: false,
  dryRuns: [] as (string | null)[],
  designReads: 0,
};

vi.mock("./client", async (original) => ({
  ...(await original<typeof import("./client")>()),
  api: vi.fn(async (path: string, init?: { body?: unknown }) => {
    if (path === "/design") {
      server.designReads += 1;
      return { project: { revision: server.stuck ? "r1" : `r${server.revision}` }, defs: {} };
    }
    if (path === "/diagnostics") return [];
    const body = init?.body as { base_revision: string | null };
    server.dryRuns.push(body.base_revision);
    if (server.dup) throw new ApiError(409, "already_exists", "Part `NEW` already exists");
    if (body.base_revision !== `r${server.revision}`)
      throw new ApiError(409, "revision_conflict", "The design changed");
    return { cli: ["fune x"], changed: [], diagnostics: [] };
  }),
}));

const OPS: Op[] = [{ op: "remove_maneuver", id: "RAISE" }];
const settle = () => new Promise((resolve) => setTimeout(resolve, 50));

describe("dry_run の版ずれからの回復", () => {
  let qc: QueryClient;
  beforeEach(() => {
    Object.assign(server, { revision: 2, stuck: false, dup: false, dryRuns: [], designReads: 0 });
    qc = new QueryClient();
    qc.setQueryData(keys.design, { project: { revision: "r1" }, defs: { budget_kinds: [] } });
    // 設計は画面が見ている（読み直しの対象）
    const design = new QueryObserver(qc, {
      queryKey: keys.design,
      queryFn: () => import("./client").then((m) => m.api("/design")),
      staleTime: Number.POSITIVE_INFINITY,
    });
    design.subscribe(() => {});
  });
  afterEach(() => qc.clear());

  it("版ずれで弾かれたら設計を読み直し、新しい revision で 1 回だけ問い合わせ直して通る", async () => {
    const r = await qc.fetchQuery(dryRunOptions(qc, OPS, false));
    expect(r.cli).toEqual(["fune x"]);
    expect(server.dryRuns).toEqual(["r1", "r2"]);
    expect(server.designReads).toBeGreaterThan(0);
    // 進んだ revision のキーにも結果が入っている（描き直しで取り直さない）
    expect(qc.getQueryData(keys.dryRun("r2", JSON.stringify(OPS)))).toEqual(r);
  });

  it("画面が見ている別の導出データ（解析など）の読み直しが遅くても、設計が読めれば送り直す", async () => {
    // https://github.com/akira-nkjm/iwafune/pull/610#pullrequestreview-6188767618
    const slow = new QueryObserver(qc, {
      queryKey: keys.analysisResults,
      queryFn: () => new Promise<never>(() => {}),
    });
    slow.subscribe(() => {});
    const recovered = qc.fetchQuery(dryRunOptions(qc, OPS, false));
    const outcome = await Promise.race([
      recovered.then(() => "recovered"),
      new Promise((resolve) => setTimeout(() => resolve("waiting"), 200)),
    ]);
    expect(outcome).toBe("recovered");
    expect(server.dryRuns).toEqual(["r1", "r2"]);
    // 画面の導出データの読み直しは、待たずに始めている
    expect(qc.getQueryState(keys.analysisResults)?.fetchStatus).toBe("fetching");
  });

  it("設計の下の問い合わせ（部品の詳細など）の読み直しが遅くても、設計が読めれば送り直す", async () => {
    // https://github.com/akira-nkjm/iwafune/pull/746#discussion_r4976150611
    const slow = new QueryObserver(qc, {
      queryKey: [...keys.design, "part", "BUS_FRAME"],
      queryFn: () => new Promise<never>(() => {}),
    });
    slow.subscribe(() => {});
    const outcome = await Promise.race([
      qc.fetchQuery(dryRunOptions(qc, OPS, false)).then(() => "recovered"),
      new Promise((resolve) => setTimeout(() => resolve("waiting"), 200)),
    ]);
    expect(outcome).toBe("recovered");
    expect(server.dryRuns).toEqual(["r1", "r2"]);
  });

  it("読み直しても revision が進まなければ送り直さず、版ずれの理由を返す（ループしない）", async () => {
    server.stuck = true;
    await expect(qc.fetchQuery(dryRunOptions(qc, OPS, false))).rejects.toMatchObject({
      revisionConflict: true,
    });
    expect(server.dryRuns).toEqual(["r1"]);
  });

  it("送り直してもまた版ずれなら止まる（2 回しか問い合わせない）", async () => {
    // 読み直しのたびにさらに進む外の編集
    const { api } = await import("./client");
    vi.mocked(api).mockImplementationOnce(async () => {
      throw new ApiError(409, "revision_conflict", "The design changed");
    });
    vi.mocked(api).mockImplementationOnce(async () => ({
      project: { revision: "r3" },
      defs: {},
    }));
    vi.mocked(api).mockImplementationOnce(async () => {
      throw new ApiError(409, "revision_conflict", "The design changed");
    });
    await expect(qc.fetchQuery(dryRunOptions(qc, OPS, false))).rejects.toMatchObject({
      revisionConflict: true,
    });
  });

  it("ops を作るのに読んだ revision を渡すと、設計は読み直すが、新しい revision では試さない", async () => {
    await expect(qc.fetchQuery(dryRunOptions(qc, OPS, false, "r1"))).rejects.toMatchObject({
      revisionConflict: true,
    });
    expect(server.dryRuns).toEqual(["r1"]);
    expect(server.designReads).toBeGreaterThan(0);
  });

  it("版ずれ以外の 409（ID の重複など）は読み直さず、そのまま弾かれた理由にする", async () => {
    server.dup = true;
    const observer = new QueryObserver(qc, dryRunOptions(qc, OPS, false));
    const stop = observer.subscribe(() => {});
    await settle();
    const err = observer.getCurrentResult().error;
    expect(err?.revisionConflict).toBe(false);
    expect(err?.message).toContain("already exists");
    expect(server.dryRuns).toEqual(["r1"]);
    expect(server.designReads).toBe(0);
    stop();
  });
});
