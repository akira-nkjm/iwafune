import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { getT } from "@/i18n";
import { ShapeNotices } from "./ShapeNotices";
import { ShapeFileError } from "./shape-file";

it("描けない理由と、大きさの食い違いを並べる。知らせが無ければ何も出さない", () => {
  const L = getT().systems.layout3d.shapeFile;
  const html = renderToStaticMarkup(
    <QueryClientProvider client={new QueryClient()}>
      <ShapeNotices
        notices={[
          { kind: "failed", file: "a.glb", error: new ShapeFileError("too_fine") },
          { kind: "failed", file: "b.glb", error: new Error("No such shape file") },
          {
            kind: "size",
            part: "STT",
            file: "c.glb",
            extent: [100, 200, 300],
            size: [0.1, 0.2, 0.3],
          },
        ]}
      />
    </QueryClientProvider>,
  );
  expect(html).toContain(L.failed("a.glb", L.reason.too_fine));
  expect(html).toContain(L.failed("b.glb", "No such shape file"));
  expect(html).toContain(L.extent("STT", "c.glb"));
  expect(html).toContain(L.check);
  expect(renderToStaticMarkup(<ShapeNotices notices={[]} />)).toBe("");
});
