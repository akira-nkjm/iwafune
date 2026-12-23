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

const VOID = new Set(["br", "hr", "img", "input", "meta", "link", "path", "circle", "rect"]);

/** `role="meter"` を持つ各要素について、その祖先の要素の属性の文字列（外側から）。要素の入れ子を開き・閉じタグで追う */
function meterAncestors(html: string): string[][] {
  const stack: { tag: string; attrs: string }[] = [];
  const found: string[][] = [];
  for (const m of html.matchAll(/<(\/?)([a-zA-Z][\w-]*)([^>]*?)(\/?)>/g)) {
    const [, closing, tag = "", attrs = "", selfClosing] = m;
    if (closing) {
      while (stack.length > 0 && stack.pop()?.tag !== tag);
      continue;
    }
    if (attrs.includes('role="meter"')) found.push(stack.map((s) => s.attrs));
    if (!selfClosing && !VOID.has(tag)) stack.push({ tag, attrs });
  }
  return found;
}

describe("KpiCard の目盛りバー", () => {
  const html = (props: { loading?: boolean; ratio?: number | null; barLabel?: string }) =>
    renderToStaticMarkup(
      <QueryClientProvider client={new QueryClient()}>
        <KpiCard label="質量" value="1" ratio={props.ratio ?? null} {...props} />
      </QueryClientProvider>,
    );

  it("読み込み中は 0% のメーターとして読み上げさせない", () => {
    const out = html({ loading: true, ratio: 0.4, barLabel: "質量の使用率" });
    // メーターは支援技術から隠した枠の子孫にだけある（文字列の位置ではなく、要素の入れ子で確かめる）
    expect(meterAncestors(out)).toHaveLength(1);
    for (const ancestors of meterAncestors(out))
      expect(ancestors.some((attrs) => attrs.includes('aria-hidden="true"'))).toBe(true);
    // 読み込み中でなければ、隠さない
    for (const ancestors of meterAncestors(html({ ratio: 0.4, barLabel: "質量の使用率" })))
      expect(ancestors.some((attrs) => attrs.includes('aria-hidden="true"'))).toBe(false);
  });

  it("読み込み中でも、測れるものが無いカードは破線のまま（0% にしない）", () => {
    expect(html({ loading: true, ratio: null })).toContain("border-dashed");
  });

  it("barLabel が無ければカードのラベルをバーの名前にする", () => {
    expect(html({ ratio: 0.4 })).toContain('aria-label="質量"');
    expect(html({ ratio: 0.4, barLabel: "使用率" })).toContain('aria-label="使用率"');
  });
});

describe("KpiCard の値", () => {
  const html = (value: string, valueWraps?: boolean) =>
    renderToStaticMarkup(<KpiCard label="x" value={value} valueWraps={valueWraps} ratio={null} />);
  /** 値を直接囲む要素の属性 */
  const attrsOf = (out: string, value: string) =>
    out
      .slice(0, out.indexOf(`>${value}<`))
      .split("<")
      .at(-1);

  it("量は値と単位を離さず、文は折り返す", () => {
    expect(attrsOf(html("4.50 kg"), "4.50 kg")).toContain("whitespace-nowrap");
    const text = attrsOf(html("1 node needs attention", true), "1 node needs attention");
    expect(text).toContain("text-[24px]");
    expect(text).not.toContain("whitespace-nowrap");
  });
});
