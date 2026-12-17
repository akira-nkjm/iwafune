import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { KpiCard } from "./KpiCard";
import { TickBar } from "./TickBar";

/** 濃く高い棒（marker）の位置 */
function markerIndex(html: string): number {
  const ticks = html.match(/<span class="tick[^"]*"/g) ?? [];
  return ticks.findIndex((s) => s.includes("h-full"));
}

describe("TickBar の marker", () => {
  it("0 でも先頭の 1 本が出る（出さない扱いにしない）", () => {
    expect(markerIndex(renderToStaticMarkup(<TickBar ratio={0.5} marker={0} />))).toBe(0);
  });

  it("1 で末尾、途中は位置の棒", () => {
    expect(markerIndex(renderToStaticMarkup(<TickBar ratio={0.5} marker={1} ticks={10} />))).toBe(
      9,
    );
    expect(markerIndex(renderToStaticMarkup(<TickBar ratio={0.5} marker={0.5} ticks={10} />))).toBe(
      4,
    );
  });

  it("marker を渡さなければ強調の棒は無い", () => {
    expect(markerIndex(renderToStaticMarkup(<TickBar ratio={0.5} />))).toBe(-1);
  });
});

describe("KpiCard の目盛りバー", () => {
  const html = (props: { loading?: boolean; ratio?: number | null; barLabel?: string }) =>
    renderToStaticMarkup(
      <QueryClientProvider client={new QueryClient()}>
        <KpiCard label="質量" value="1" ratio={props.ratio ?? null} {...props} />
      </QueryClientProvider>,
    );

  it("読み込み中は 0% のメーターとして読み上げさせない", () => {
    const out = html({ loading: true, ratio: 0.4, barLabel: "質量の使用率" });
    // メーターは支援技術から隠した枠の中にだけある
    const bar = out.slice(out.indexOf('aria-hidden="true"'));
    expect(out).toContain('aria-hidden="true"');
    expect(out.slice(0, out.indexOf('aria-hidden="true"'))).not.toContain('role="meter"');
    expect(bar).toContain('role="meter"');
  });

  it("読み込み中でも、測れるものが無いカードは破線のまま（0% にしない）", () => {
    expect(html({ loading: true, ratio: null })).toContain("border-dashed");
  });

  it("barLabel が無ければカードのラベルをバーの名前にする", () => {
    expect(html({ ratio: 0.4 })).toContain('aria-label="質量"');
    expect(html({ ratio: 0.4, barLabel: "使用率" })).toContain('aria-label="使用率"');
  });
});
