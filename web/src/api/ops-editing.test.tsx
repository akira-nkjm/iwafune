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

/** キャッシュの設計が r2 のときに編集を送り、返事を待つ間の r1・r2 についての結果と、送った revision を返す */
async function whileSending(edit: Pick<OpsRequest, "revision">) {
  const fetcher = vi.fn((_url: string, _init?: RequestInit) => new Promise<Response>(() => {}));
  vi.stubGlobal("fetch", fetcher);
  const client = new QueryClient();
  client.setQueryData(keys.design, {
    ...fixture,
    project: { ...fixture.project, revision: "r2" },
  });
  const editing = (revision: string) =>
    renderToStaticMarkup(
      <QueryClientProvider client={client}>
        <Editing revision={revision} />
      </QueryClientProvider>,
    ) === "true";
  expect([editing("r1"), editing("r2")]).toEqual([false, false]);
  void client
    .getMutationCache()
    .build(client, applyOpsOptions(client))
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
