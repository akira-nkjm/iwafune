import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { getT } from "@/i18n";
import { fixture } from "@/test/fixture";
import { AttrTable } from "./AttrTable";

vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));
vi.mock("@/api/ops", () => ({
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
