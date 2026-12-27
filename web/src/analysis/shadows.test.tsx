import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { keys } from "@/api/keys";
import type { CasterWindows } from "@/api/types";
import { setLang } from "@/i18n";
import { fixture } from "@/test/fixture";
import { ShadowLegend, shadowColor, visiblePhases } from "./shadows";

vi.mock("@/i18n", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/i18n")>();
  return { ...actual, useT: () => actual.getT() };
});
afterEach(() => setLang("ja"));

const w = (start: number, end: number) => ({ start, end, duration: end - start });
const moon: CasterWindows = {
  caster: "moon",
  central: true,
  outer: [w(0, 100)],
  umbra: [w(1, 99)],
};
const earth: CasterWindows = { caster: "earth", central: false, outer: [w(50, 900)], umbra: [] };

function legend(shadows: CasterWindows[] | undefined): string {
  const client = new QueryClient({ defaultOptions: { queries: { enabled: false } } });
  const entry = (label: string, label_en: string) => ({ label, label_en });
  client.setQueryData(keys.defs, {
    ...fixture.defs,
    labels: {
      ...fixture.defs.labels,
      enum: { central_body: { earth: entry("地球", "Earth"), moon: entry("月", "Moon") } },
    },
  });
  const html = renderToStaticMarkup(
    <QueryClientProvider client={client}>
      <ShadowLegend shadows={shadows} />
    </QueryClientProvider>,
  );
  return html.replaceAll(/<[^>]+>/g, "|").replaceAll(/\|+/g, "|");
}

describe("影の帯の凡例", () => {
  it("中心天体の影だけなら、天体の名前を書かない", () => {
    expect(legend([{ ...moon, caster: "earth" }])).toBe("|半影|本影|");
  });

  it("ほかの天体も影を落とすなら、天体ごとに分けて名前を書く", () => {
    expect(legend([moon, earth])).toBe("|月の半影|月の本影|地球の半影|");
    setLang("en");
    expect(legend([moon, earth])).toBe("|Penumbra of Moon|Umbra of Moon|Penumbra of Earth|");
    expect(shadowColor(moon)).not.toBe(shadowColor(earth));
  });

  it("影が無ければ何も出さない", () => {
    expect(legend(undefined)).toBe("");
    expect(legend([])).toBe("");
  });

  it("見えない段（幅が無い、本影と同じ区間）を数えない", () => {
    expect(visiblePhases({ ...moon, umbra: [w(0, 100)] })).toEqual(["umbra"]);
    expect(visiblePhases({ ...moon, outer: [w(5, 5)], umbra: [w(5, 5)] })).toEqual([]);
  });
});
