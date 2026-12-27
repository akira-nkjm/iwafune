import { MutationObserver, QueryClient, QueryObserver } from "@tanstack/react-query";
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
  /** 送った版が今の版と同じでも、確かめる前に外で進む回数 */
  advanceOnDryRun: 0,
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
    if (body.base_revision === `r${server.revision}` && server.advanceOnDryRun > 0) {
      server.advanceOnDryRun -= 1;
      server.revision += 1;
    }
    if (body.base_revision !== `r${server.revision}`)
      throw new ApiError(409, "revision_conflict", "The design changed");
    return { cli: ["fune x"], changed: [], diagnostics: [] };
  }),
}));

const OPS: Op[] = [{ op: "remove_maneuver", id: "RAISE" }];
const settle = () => new Promise((resolve) => setTimeout(resolve, 50));
const applyingNow = (qc: QueryClient) => qc.isMutating({ mutationKey: keys.applyOps }) > 0;

/** `useDryRun` と同じ: 設計が読み直されるか、確定の最中かが変わったら、今の revision で問い合わせの設定を作り直す */
function watchDryRun(qc: QueryClient, read?: string) {
  const options = () => dryRunOptions(qc, OPS, applyingNow(qc), read);
  const observer = new QueryObserver(qc, options());
  let last = "";
  const rebuild = () => {
    const next = options();
    const sig = JSON.stringify([next.queryKey, next.enabled]);
    if (sig === last) return;
    last = sig;
    observer.setOptions(next);
  };
  const stops = [
    observer.subscribe(() => {}),
    qc.getQueryCache().subscribe(rebuild),
    qc.getMutationCache().subscribe(rebuild),
  ];
  return { observer, stop: () => stops.forEach((stop) => void stop()) };
}

describe("dry_run の版ずれからの回復", () => {
  let qc: QueryClient;
  beforeEach(() => {
    Object.assign(server, {
      revision: 2,
      stuck: false,
      dup: false,
      advanceOnDryRun: 0,
      dryRuns: [],
      designReads: 0,
    });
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

  it("版ずれで弾かれたら設計を読み直し、進んだ revision で 1 回だけ問い合わせ直して通る", async () => {
    const dry = watchDryRun(qc);
    await settle();
    expect(dry.observer.getCurrentResult().data?.cli).toEqual(["fune x"]);
    expect(dry.observer.getCurrentResult().error).toBeNull();
    // 回復した側と、キーが変わった側の両方が送ることはない
    expect(server.dryRuns).toEqual(["r1", "r2"]);
    expect(server.designReads).toBeGreaterThan(0);
    dry.stop();
  });

  it("古い revision のキーに、新しい revision の結果を入れない（外の取り消しで元の版に戻っても、古い結果を出さない）", async () => {
    const dry = watchDryRun(qc);
    await settle();
    const json = JSON.stringify(OPS);
    expect(qc.getQueryData(keys.dryRun("r1", json))).toBeUndefined();
    expect(qc.getQueryData(keys.dryRun("r2", json))).toBeDefined();
    dry.stop();
  });

  it("回復の最中に確定が始まったら、新しい revision の dry_run を飛ばさない", async () => {
    const dry = watchDryRun(qc);
    let finish = () => {};
    const applying = new MutationObserver(qc, {
      mutationKey: keys.applyOps,
      mutationFn: () => new Promise<void>((resolve) => (finish = resolve)),
    });
    void applying.mutate();
    await settle();
    expect(server.designReads).toBeGreaterThan(0);
    expect(server.dryRuns).toEqual(["r1"]);
    finish();
    await settle();
    expect(server.dryRuns).toEqual(["r1", "r2"]);
    dry.stop();
  });

  it("画面が見ている別の導出データ（解析など）の読み直しが遅くても、設計が読めれば問い合わせ直す", async () => {
    // https://github.com/akira-nkjm/iwafune/pull/610#pullrequestreview-6188767618
    const slow = new QueryObserver(qc, {
      queryKey: keys.analysisResults,
      queryFn: () => new Promise<never>(() => {}),
    });
    slow.subscribe(() => {});
    const dry = watchDryRun(qc);
    await settle();
    expect(dry.observer.getCurrentResult().data?.cli).toEqual(["fune x"]);
    expect(server.dryRuns).toEqual(["r1", "r2"]);
    // 画面の導出データの読み直しは、待たずに始めている
    expect(qc.getQueryState(keys.analysisResults)?.fetchStatus).toBe("fetching");
    dry.stop();
  });

  it("設計の下の問い合わせ（部品の詳細など）の読み直しが遅くても、版ずれの読み直しは終わる", async () => {
    // https://github.com/akira-nkjm/iwafune/pull/746#discussion_r4976150611
    const slow = new QueryObserver(qc, {
      queryKey: [...keys.design, "part", "BUS_FRAME"],
      queryFn: () => new Promise<never>(() => {}),
    });
    slow.subscribe(() => {});
    // 読み直しが終わると、弾かれた理由が返る（終わらなければ「読み直しています」のまま）
    const outcome = await Promise.race([
      qc.fetchQuery(dryRunOptions(qc, OPS, false)).catch(() => "refreshed"),
      new Promise((resolve) => setTimeout(() => resolve("waiting"), 200)),
    ]);
    expect(outcome).toBe("refreshed");
  });

  it("読み直しても revision が進まなければ送り直さず、版ずれの理由を返す（ループしない）", async () => {
    server.stuck = true;
    const dry = watchDryRun(qc);
    await settle();
    expect(dry.observer.getCurrentResult().error?.revisionConflict).toBe(true);
    expect(server.dryRuns).toEqual(["r1"]);
    // 「読み直す」を押したときに設計が読めれば、そこから回復する
    server.stuck = false;
    const { refetch: reload } = dry.observer.getCurrentResult();
    void reload();
    await settle();
    expect(dry.observer.getCurrentResult().data?.cli).toEqual(["fune x"]);
    expect(server.dryRuns).toEqual(["r1", "r1", "r2"]);
    dry.stop();
  });

  it("問い合わせ直す前にさらに外で進んだら、もう一度読み直して追いつく", async () => {
    server.advanceOnDryRun = 1;
    const dry = watchDryRun(qc);
    await settle();
    expect(dry.observer.getCurrentResult().data?.cli).toEqual(["fune x"]);
    expect(server.dryRuns).toEqual(["r1", "r2", "r3"]);
    dry.stop();
  });

  it("ops を作るのに読んだ revision を渡すと、設計は読み直すが、新しい revision では試さない", async () => {
    const dry = watchDryRun(qc, "r1");
    await settle();
    expect(dry.observer.getCurrentResult().error?.revisionConflict).toBe(true);
    expect(server.dryRuns).toEqual(["r1"]);
    expect(server.designReads).toBeGreaterThan(0);
    dry.stop();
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
