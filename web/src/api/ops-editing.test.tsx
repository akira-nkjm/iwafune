import { QueryClient, QueryClientProvider, QueryObserver } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { fixture } from "@/test/fixture";
import { historyStepOptions } from "./history";
import { keys } from "./keys";
import { applyOpsOptions, type OpsRequest, setTextOptions } from "./ops-apply";
import { useEditingFrom } from "./ops-editing";
import { q } from "./queries";

vi.mock("sonner", () => ({ toast: { success: vi.fn(), error: vi.fn(), message: vi.fn() } }));

afterEach(() => vi.unstubAllGlobals());

const designAt = (revision: string) => ({
  ...fixture,
  project: { ...fixture.project, revision },
});

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });

function Editing({ revision }: { revision: string }) {
  return String(useEditingFrom(revision));
}

/** `revision` の設計を描いているとき、それをもとにした編集が続いているとみなすか */
const editingAt = (client: QueryClient, revision: string) =>
  renderToStaticMarkup(
    <QueryClientProvider client={client}>
      <Editing revision={revision} />
    </QueryClientProvider>,
  ) === "true";

const editingNow = (client: QueryClient) => ({
  r1: editingAt(client, "r1"),
  r2: editingAt(client, "r2"),
});

/**
 * キャッシュの設計が `cached`（null なら、まだ読んでいない）のときに編集を送り、返事を待っているところまで進める。
 * `reloaded` は、編集を始めてから送るまでの間に読み直した設計の revision
 */
async function send(
  edit: Pick<OpsRequest, "revision">,
  { cached = "r2", reloaded }: { cached?: string | null; reloaded?: string } = {},
) {
  let answer: (r: Response) => void = () => {};
  const fetcher = vi.fn(
    (_url: string, _init?: RequestInit) =>
      new Promise<Response>((resolve) => {
        answer = resolve;
      }),
  );
  vi.stubGlobal("fetch", fetcher);
  const client = new QueryClient();
  if (cached) client.setQueryData(keys.design, designAt(cached));
  expect(editingNow(client)).toEqual({ r1: false, r2: false });
  const options = applyOpsOptions(client);
  const { onMutate } = options;
  const done = client
    .getMutationCache()
    .build(client, {
      ...options,
      onMutate: async (...args) => {
        const before = await onMutate?.(...args);
        if (reloaded) client.setQueryData(keys.design, designAt(reloaded));
        return before as NonNullable<typeof before>;
      },
    })
    .execute({ ops: [], summary: "", ...edit })
    .catch(() => null);
  await vi.waitFor(() => expect(fetcher).toHaveBeenCalled());
  const sent = JSON.parse(String(fetcher.mock.calls[0]?.[1]?.body)).base_revision;
  return { client, sent, done, answer: (r: Response) => answer(r) };
}

const applied = { cli: [], changed: [{ path: "view/electrical.toml" }], diagnostics: [] };

describe("送っている編集のもとにした設計", () => {
  it("編集が持つ revision についてだけ編集中とみなす（ドラッグ中に設計が新しくなっても、新しい図を止めない）", async () => {
    const { client, sent } = await send({ revision: "r1" });
    expect(sent).toBe("r1");
    expect(editingNow(client)).toEqual({ r1: true, r2: false });
  });

  it("編集が持っていなければ、キャッシュにある設計のものとみなす", async () => {
    const { client, sent } = await send({});
    expect(sent).toBe("r2");
    expect(editingNow(client)).toEqual({ r1: false, r2: true });
  });

  it("編集を始めてから送るまでに設計を読み直しても、記録した revision を送る", async () => {
    const { client, sent } = await send({}, { reloaded: "r3" });
    expect(sent).toBe("r2");
    expect(editingNow(client)).toEqual({ r1: false, r2: true });
  });

  it("設計を読む前に始めた編集は、送るまでに設計を読んでも、もとの設計なしで送る", async () => {
    const { client, sent } = await send({}, { cached: null, reloaded: "r2" });
    expect(sent).toBeNull();
    expect(editingNow(client)).toEqual({ r1: false, r2: false });
  });
});

describe("編集が終わったら、編集中とみなさない", () => {
  it.each([
    ["通った", json(applied)],
    ["弾かれた", json({ code: "io", message: "disk full", diagnostics: [] }, 500)],
  ])("%s", async (_, response) => {
    const { client, done, answer } = await send({});
    expect(editingNow(client).r2).toBe(true);
    answer(response);
    await done;
    expect(editingNow(client)).toEqual({ r1: false, r2: false });
  });

  /** 編集が通ったあとの読み直しを、終わらせずに待たせる（設計を読み直したことにするには `reread` を呼ぶ） */
  const holdRefresh = (client: QueryClient) =>
    vi.spyOn(client, "invalidateQueries").mockImplementation(() => new Promise(() => {}));

  const reread = (client: QueryClient, revision: string) =>
    client.setQueryData(keys.design, designAt(revision));

  it("書き終えた編集を取り消してもとの設計に戻ったら、ほかの読み直しが残っていても", async () => {
    const { client, answer } = await send({});
    const refresh = holdRefresh(client);
    answer(json(applied));
    await vi.waitFor(() => expect(refresh).toHaveBeenCalled());
    expect(editingNow(client).r2).toBe(true);
    // 新しい設計を読んでも、まだ古い設計を描いている間は続いている
    reread(client, "r3");
    expect(editingNow(client).r2).toBe(true);
    // 取り消しが通ったかどうかの返事は見ない
    reread(client, "r2");
    expect(editingNow(client).r2).toBe(false);
  });

  it("設計が変わらなかったら、設計を読み直したところで", async () => {
    const { client, answer } = await send({});
    const refresh = holdRefresh(client);
    answer(json({ ...applied, changed: [] }));
    await vi.waitFor(() => expect(refresh).toHaveBeenCalled());
    expect(editingNow(client).r2).toBe(true);
    reread(client, "r2");
    expect(editingNow(client).r2).toBe(false);
  });

  it("返事より先に設計がもとに戻っていても、返事のあとに設計を読み直すまでは編集中とみなす", async () => {
    const { client, answer } = await send({});
    const refresh = holdRefresh(client);
    reread(client, "r3");
    reread(client, "r2");
    expect(editingNow(client).r2).toBe(true);
    answer(json(applied));
    await vi.waitFor(() => expect(refresh).toHaveBeenCalled());
    expect(editingNow(client).r2).toBe(true);
    reread(client, "r2");
    expect(editingNow(client).r2).toBe(false);
  });
});

describe("取り消し・やり直しと重なった編集", () => {
  it("やり直しのあとに書き込まれたら、読み直した設計を描くまで編集中とみなす", async () => {
    let revision = "r2";
    /** 取り消しで戻る設計 */
    let undone = "r1";
    let holding: Promise<void> | undefined;
    const hold = () => {
      let release = () => {};
      holding = new Promise((resolve) => {
        release = resolve;
      });
      return () => {
        holding = undefined;
        release();
      };
    };
    let convert: (r: Response) => void = () => {};
    const step = (action: string) => json({ action, changed: applied.changed, edit_cli: [] });
    const calls: string[] = [];
    vi.stubGlobal("fetch", async (url: string) => {
      const path = url.replace(/^.*\/api\/v1/, "");
      calls.push(path);
      switch (path) {
        case "/design":
          await holding;
          return json(designAt(revision));
        case "/undo":
          revision = undone;
          return step("undo");
        case "/redo":
          revision = "r2";
          return step("redo");
        case "/ops/from_text":
          return new Promise<Response>((resolve) => {
            convert = resolve;
          });
        case "/ops":
          revision = "r3";
          return json(applied);
        default:
          // ほかの導出データの読み直しは終わらない
          return new Promise<Response>(() => {});
      }
    });

    const client = new QueryClient();
    const stops = [
      new QueryObserver(client, q.design()).subscribe(() => {}),
      new QueryObserver(client, q.diagnostics()).subscribe(() => {}),
    ];
    const reads = (r: string) =>
      vi.waitFor(() => {
        expect(
          client.getQueryData<{ project: { revision: string } }>(keys.design)?.project,
        ).toEqual(expect.objectContaining({ revision: r }));
        expect(client.isFetching({ queryKey: keys.design, exact: true })).toBe(0);
      });
    await reads("r2");

    const cache = client.getMutationCache();
    void cache
      .build(client, setTextOptions(client))
      .execute({ path: "OBC.mass", value: "1 kg", summary: "" });
    await vi.waitFor(() => expect(calls).toContain("/ops/from_text"));
    void cache.build(client, historyStepOptions(client)).execute("undo");
    await reads("r1");
    void cache.build(client, historyStepOptions(client)).execute("redo");
    await reads("r2");
    expect(editingNow(client).r2).toBe(true);

    // 編集が書き込まれ、設計の読み直しを待っている間
    const release = hold();
    const before = calls.filter((c) => c === "/design").length;
    convert(json({ op: "set_value" }));
    await vi.waitFor(() =>
      expect(calls.filter((c) => c === "/design").length).toBeGreaterThan(before),
    );
    expect(calls).toContain("/ops");
    expect(editingNow(client).r2).toBe(true);

    // 読み直しても、まだ r2 の図を描いている間は続き、r3 を描いたら終わる
    release();
    await reads("r3");
    expect(client.isMutating({ mutationKey: keys.applyOps })).toBe(1);
    expect(editingNow(client).r2).toBe(true);
    expect(editingAt(client, "r3")).toBe(false);

    // この編集を取り消して r2 に戻っても、残りの読み直しは待たない
    undone = "r2";
    void cache.build(client, historyStepOptions(client)).execute("undo");
    await reads("r2");
    expect(client.isMutating({ mutationKey: keys.applyOps })).toBe(1);
    expect(editingNow(client).r2).toBe(false);
    for (const stop of stops) stop();
  });
});
