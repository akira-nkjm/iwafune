/**
 * docs/ の Markdown の画像（`![…](../assets/figures/x.svg)`）を、サイトが配るファイルの URL に書き換える remark プラグイン。
 * Astro の画像処理は通さない（docs/ の図は SVG が多く、そのまま配るほうが確かなため）。書き換えの規則は lib/routes.ts の
 * `rewriteImage`。配るのは integrations/docs-files.ts。
 */
import type { Root } from "mdast";
import type { Plugin } from "unified";
import { visit } from "unist-util-visit";
import { docFileRel, rewriteImage } from "../lib/routes.ts";
import { BASE, docsDir } from "../lib/site.ts";
import type { DocsLinksOptions } from "./remark-docs-links.ts";

/** HTML の `<img src="…">` の src を書き換える。 */
function rewriteHtmlSrcs(html: string, rewrite: (url: string) => string): string {
  return html.replace(/(<img\s[^>]*?src=)(["'])(.*?)\2/gi, (_m, head, q, url) => {
    return `${head}${q}${rewrite(url)}${q}`;
  });
}

const remarkDocsImages: Plugin<[DocsLinksOptions?], Root> = (options = {}) => {
  const docs = options.docsDir ?? docsDir();
  const base = options.base ?? BASE;
  return (tree, file) => {
    if (!file.path) return;
    const fileRel = docFileRel(docs, file.path);
    const rewrite = (url: string) => rewriteImage(url, { fileRel, base });
    // 参照形式の画像は、リンクの書き換えを受けた定義ではなく、元の URL から画像の URL にする。
    const definitions = new Map<string, { url: string; title: string | null | undefined }>();
    visit(tree, "definition", (node) => {
      const original = (node.data as { docsOriginalUrl?: string } | undefined)?.docsOriginalUrl;
      // 同じ識別子の定義が複数あるときは、先のものを使う（CommonMark）。
      if (definitions.has(node.identifier)) return;
      definitions.set(node.identifier, { url: original ?? node.url, title: node.title });
    });
    visit(tree, "imageReference", (node, index, parent) => {
      const definition = definitions.get(node.identifier);
      if (!definition || !parent || index === undefined) return;
      parent.children[index] = {
        type: "image",
        url: rewrite(definition.url),
        alt: node.alt,
        title: definition.title ?? null,
      };
    });
    visit(tree, (node) => {
      if (node.type === "image") {
        node.url = rewrite(node.url);
      } else if (node.type === "html") {
        node.value = rewriteHtmlSrcs(node.value, rewrite);
      }
    });
  };
};

export default remarkDocsImages;
