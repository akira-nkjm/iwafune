/**
 * docs の画面写真の目印（`<!-- screenshot: <route> — <description> -->`、状態を指定するなら
 * `<!-- screenshot: <route> as <name> — <description> -->`）の読み取りと、ファイル名の決め方。
 * ビルド用の remark プラグインと scripts/capture-shots.ts が同じ規則を使う（正本はここだけ）。
 */

import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import remarkParse from "remark-parse";
import { unified } from "unified";
import { visit } from "unist-util-visit";
import { stripFrontmatter } from "./docs-meta.ts";

/** 目印 1 つ。 */
export interface ShotMarker {
  /** GUI のルート（例 `/design/components`）。 */
  route: string;
  /** 名前（`as <name>`）。同じルートの特定の状態を撮る写真に付ける。無ければ、そのルートをそのまま開いた写真。 */
  name?: string;
  /** 写真の説明（写真がまだないときに枠に表示する）。 */
  description: string;
}

const MARKER =
  /^\s*screenshot:\s*(\/\S*)(?:\s+as\s+([a-z0-9]+(?:-[a-z0-9]+)*))?\s+(?:—|–|--|-)\s+([\s\S]+?)\s*$/;

/** GUI の origin の中のルートか（`//host/…` や `/\host/…` は別の origin になり、撮影用のトークンが外へ出る）。 */
function isSameOriginRoute(route: string): boolean {
  // `//gui.invalid/` のようなホスト付きは、仮のホストと同じ名前でも実際の GUI の origin とは別なので、先に除く。
  if (!/^\/(?![/\\])/.test(route)) return false;
  const origin = "http://gui.invalid";
  try {
    return new URL(route, origin).origin === origin;
  } catch {
    return false;
  }
}

/** HTML コメントの中身（`<!--` と `-->` の間）から目印を読む。目印でなければ null。 */
export function parseMarker(comment: string): ShotMarker | null {
  const m = MARKER.exec(comment);
  if (!m?.[1] || !m[3] || !isSameOriginRoute(m[1])) return null;
  const description = m[3].replace(/\s+/g, " ");
  return m[2] ? { route: m[1], name: m[2], description } : { route: m[1], description };
}

/** Markdown の構文木の html ノードの中身が目印のコメント 1 つなら読む。目印でなければ null。 */
export function markerOfHtml(html: string): ShotMarker | null {
  const comment = /^<!--([\s\S]*?)-->$/.exec(html.trim());
  return comment ? parseMarker(comment[1] ?? "") : null;
}

/**
 * Markdown の本文にある目印を全部読む。コードブロックやエスケープの読み方を自前で持たず、文書のビルドと同じ
 * パーサ（remark。GFM と数式を含む）の html ノードだけを見るので、撮る写真と、ビルドが写真に置き換える目印は食い違わない。
 * front matter も、ビルドと同じく解析の前に除く。
 */
export function findMarkers(markdown: string): ShotMarker[] {
  const out: ShotMarker[] = [];
  const tree = unified()
    .use(remarkParse)
    .use(remarkGfm)
    .use(remarkMath)
    .parse(stripFrontmatter(markdown));
  visit(tree, "html", (node) => {
    const marker = markerOfHtml(node.value);
    if (marker) out.push(marker);
  });
  return out;
}

/**
 * ルートからファイル名の元（slug）を作る。小文字にし、英数字以外の連続を `-` にし、前後の `-` を除く。
 * `/` は `home`。`/design/power/budget` は `design-power-budget`。
 */
export function shotSlug(route: string): string {
  const clean = route.split(/[?#]/)[0] ?? "";
  const slug = clean
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return slug === "" ? "home" : slug;
}

/** 写真の識別子。名前が無ければ slug のまま、あれば `<slug>--<name>`（名前の無い写真と取り違えない）。 */
export function shotId(route: string, name?: string): string {
  return name ? `${shotSlug(route)}--${name}` : shotSlug(route);
}

/** 画面写真のファイル名。日本語の画面は `<id>.ja.png`、それ以外は `<id>.png`。 */
export function shotFileName(route: string, lang: "en" | "ja", name?: string): string {
  return `${shotId(route, name)}${lang === "ja" ? ".ja" : ""}.png`;
}
