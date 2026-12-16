import remarkParse from "remark-parse";
import { unified } from "unified";
import { visit } from "unist-util-visit";
import { VFile } from "vfile";
import { expect, it } from "vitest";
import remarkDocsImages from "../src/plugins/remark-docs-images.ts";
import remarkDocsLinks from "../src/plugins/remark-docs-links.ts";

function processMarkdown(docsDir: string, value: string) {
  const options = { docsDir };
  const processor = unified()
    .use(remarkParse)
    .use(remarkDocsLinks, options)
    .use(remarkDocsImages, options);
  const file = new VFile({ path: `${docsDir}/guide/a.md`, value });
  return processor.runSync(processor.parse(file), file);
}

it("別名の docs ディレクトリでも内部リンクを解決する", () => {
  const tree = processMarkdown("/repo/manual", "[Guide](../model.md)");
  const urls: string[] = [];
  visit(tree, "link", (node) => {
    urls.push(node.url);
  });
  expect(urls).toEqual(["/iwafune/model/"]);
});

it("同じ Markdown 定義を参照する画像とリンクをそれぞれ書き換える", () => {
  const tree = processMarkdown(
    "/repo/docs",
    '![Diagram][fig] [Source][fig]\n\n[fig]: ../assets/f.svg "Title"',
  );
  const images: unknown[] = [];
  visit(tree, "image", (node) => {
    images.push(node);
  });
  expect(images).toMatchObject([
    { url: "/iwafune/docs-files/assets/f.svg", alt: "Diagram", title: "Title" },
  ]);
  visit(tree, "definition", (node) => {
    expect(node.url).toMatch(/\/blob\/main\/docs\/assets\/f\.svg$/);
  });
});

it("同じ識別子の定義が複数あるときは、先の定義の画像を使う", () => {
  const tree = processMarkdown(
    "/repo/docs",
    '![Diagram][fig]\n\n[fig]: ../assets/a.svg "A"\n[fig]: ../assets/b.svg "B"',
  );
  const images: unknown[] = [];
  visit(tree, "image", (node) => {
    images.push(node);
  });
  expect(images).toMatchObject([{ url: "/iwafune/docs-files/assets/a.svg", title: "A" }]);
});
