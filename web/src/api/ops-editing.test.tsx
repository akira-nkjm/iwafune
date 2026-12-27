import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, expect, it, vi } from "vitest";
import { fixture } from "@/test/fixture";
import { keys } from "./keys";
import { applyOpsOptions, type OpsRequest, useEditingFrom } from "./ops-apply";

afterEach(() => vi.unstubAllGlobals());

function Editing({ revision }: { revision: string }) {
  return String(useEditingFrom(revision));
}

const designAt = (revision: string) => ({
  ...fixture,
  project: { ...fixture.project, revision },
});

/**
 * キャッシュの設計が `cached`（null なら、まだ読んでいない）のときに編集を送り、返事を待つ間の r1・r2 についての結果と、
 * 送った revision を返す。`reloaded` は、編集を始めてから送るまでの間に読み直した設計の revision
 */
async function whileSending(
  edit: Pick<OpsRequest, "revision">,
  { cached = "r2", reloaded }: { cached?: string | null; reloaded?: string } = {},
) {
  const fetcher = vi.fn((_url: string, _init?: RequestInit) => new Promise<Response>(() => {}));
  vi.stubGlobal("fetch", fetcher);
  const client = new QueryClient();
  if (cached) client.setQueryData(keys.design, designAt(cached));
  const editing = (revision: string) =>
    renderToStaticMarkup(
      <QueryClientProvider client={client}>
        <Editing revision={revision} />
      </QueryClientProvider>,
    ) === "true";
  expect([editing("r1"), editing("r2")]).toEqual([false, false]);
  const options = applyOpsOptions(client);
  const { onMutate } = options;
  void client
    .getMutationCache()
    .build(client, {
      ...options,
      onMutate: async (...args) => {
        const before = await onMutate?.(...args);
        if (reloaded) client.setQueryData(keys.design, designAt(reloaded));
        return before as NonNullable<typeof before>;
      },
    })
    .execute({ ops: [], summary: "", ...edit });
  await vi.waitFor(() => expect(fetcher).toHaveBeenCalled());
  const body = JSON.parse(String(fetcher.mock.calls[0]?.[1]?.body));
  return { sent: body.base_revision, r1: editing("r1"), r2: editing("r2") };
}

it("送っている編集は、もとにした設計についてだけ編集中とみなす（ドラッグ中に設計が新しくなっても、新しい図を止めない）", async () => {
  expect(await whileSending({ revision: "r1" })).toEqual({ sent: "r1", r1: true, r2: false });
});

it("もとの設計を持たない編集は、キャッシュにある設計をもとにしたものとみなす", async () => {
  expect(await whileSending({})).toEqual({ sent: "r2", r1: false, r2: true });
});

it("編集を始めてから送るまでに設計を読み直しても、記録した revision を送る", async () => {
  expect(await whileSending({}, { reloaded: "r3" })).toEqual({ sent: "r2", r1: false, r2: true });
});

it("設計を読む前に始めた編集は、送るまでに設計を読んでも、もとの設計なしで送る", async () => {
  expect(await whileSending({}, { cached: null, reloaded: "r2" })).toEqual({
    sent: null,
    r1: false,
    r2: false,
  });
});
