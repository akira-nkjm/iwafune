/**
 * ```mermaid の図をビルド時に SVG にする（ブラウザには図のスクリプトを配らない）。
 *
 * - 色と書体は SVG の中で `var(--mermaid-…)` を参照するので、値は styles/prose.css で決める。
 *   明るい／暗いの切り替えは CSS だけで効き、描き直さない。
 * - 文字の幅は本文の書体の幅の表（data/noto-sans-jp.font-table.json）で測る。作り方は docs/development.md。
 */
import mermaid from "mermaid";
import fontTable from "../data/noto-sans-jp.font-table.json" with { type: "json" };

mermaid.initialize({
  securityLevel: "strict",
  theme: "base",
  // 書体は表と同じ名前で測る。描くときは CSS の --mermaid-fontFamily が使われる。
  themeVariables: { fontFamily: '"Noto Sans JP Variable", sans-serif', fontSize: "15px" },
  fontTables: [fontTable as never],
  deterministic: true,
});

/** 図の文章を SVG にする。`id` はページの中で重ならないもの。文法の誤りと、描けずに落とされたものがあれば投げる。 */
export async function renderDiagram(id: string, source: string): Promise<string> {
  const { svg, warnings } = await mermaid.render(id, source);
  if (warnings.length > 0) {
    throw new Error(`mermaid: ${warnings.map((w) => `${w.code}: ${w.message}`).join("; ")}`);
  }
  return svg;
}
