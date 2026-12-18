import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router";
import { expect, it, vi } from "vitest";
import { q } from "@/api/queries";
import type { PartView } from "@/api/types";
import { getT } from "@/i18n";
import { fixture } from "@/test/fixture";
import { AttrTable } from "./AttrTable";
import { PartDetail } from "./PartDetail";

vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));
vi.mock("@/api/ops", async (original) => ({
  ...(await original<typeof import("@/api/ops")>()),
  useAttrEdit: () => ({ set: () => {}, unset: () => {} }),
}));
vi.mock("@/lib/field-errors", () => ({ useFieldError: () => undefined }));

const part = fixture.parts.find((p) => p.values.power);
const render = (disabled: boolean) => {
  if (!part) throw new Error("消費電力を持つ部品がありません");
  return renderToStaticMarkup(
    <QueryClientProvider client={new QueryClient()}>
      <AttrTable defs={fixture.defs} part={part} attrIds={["power"]} disabled={disabled} />
    </QueryClientProvider>,
  );
};

// 詳細が届くと区分が並び直り、欄が作り直される。その前に編集を始めると入力欄が消えるので、届くまでは押せない
it("詳細が届く前は、値の欄を押せない", () => {
  expect(render(true)).toMatch(/<button[^>]*disabled=""/);
});

it("詳細が届いたあとは、値の欄を押せる", () => {
  const html = render(false);
  expect(html).toContain("<button");
  expect(html).not.toMatch(/<button[^>]*disabled=""/);
});

// 上の 2 つは `disabled` の転送だけを見る。次は、PartDetail が GET /parts/{id} の応答を待つあいだ編集させないことを見る
// （応答の保留は、まだ届いていない問い合わせ、届いたあとは取得済みの問い合わせで再現する）
const disabledButtons = (html: string) => html.match(/<button[^>]*disabled=""/g)?.length ?? 0;
const renderDetail = (arrived: boolean) => {
  if (!part) throw new Error("消費電力を持つ部品がありません");
  const client = new QueryClient();
  if (arrived) {
    const view: PartView = {
      part,
      sections: [{ key: "power", label: "電源", label_en: "Power", attrs: ["power"] }],
      modes: {},
      harnesses: [],
      diagnostics: [],
    };
    client.setQueryData(q.part(part.id).queryKey, view);
  }
  return renderToStaticMarkup(
    <MemoryRouter>
      <QueryClientProvider client={client}>
        <PartDetail design={fixture} item={part} onSelect={() => {}} />
      </QueryClientProvider>
    </MemoryRouter>,
  );
};

it("PartDetail は、詳細の応答が届くまで属性の値を出しても編集を始めさせない", () => {
  const pending = renderDetail(false);
  expect(pending).toContain(part?.id);
  // 届いたあとと同じ部品・同じ属性で、届く前だけ押せない欄が増える
  expect(disabledButtons(pending)).toBeGreaterThan(disabledButtons(renderDetail(true)));
});

it("PartDetail は、詳細の応答が届いたあとは属性の値を編集できる", () => {
  const arrived = renderDetail(true);
  const pending = renderDetail(false);
  expect(disabledButtons(arrived)).toBeLessThan(disabledButtons(pending));
  expect(arrived).toContain(part?.values.power?.display);
});
