import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter, Route, Routes } from "react-router";
import { describe, expect, it } from "vitest";
import { getT } from "@/i18n";
import { OrbitPage } from "./OrbitPage";

function render(url: string): string {
  return renderToStaticMarkup(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter initialEntries={[url]}>
        <Routes>
          <Route path="conditions/orbit/:tab?" element={<OrbitPage />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe("軌道のページのタブ", () => {
  const m = getT().conditions;

  it("概要と、ビューワーの 2 つのタブを URL に載せる", () => {
    const html = render("/conditions/orbit");
    expect(html).toContain(m.orbitTabs.overview);
    expect(html).toContain(m.orbitTabs.viewer);
    expect(html).toContain('href="/conditions/orbit/viewer"');
    // 概要のタブにはビューワーの中身は出ない
    expect(html).not.toContain(m.viewer.phases);
  });

  it("ビューワーのタブは、軌道のビューを読む間の読み込み表示を出し、概要の設定は出さない", () => {
    const html = render("/conditions/orbit/viewer");
    expect(html).toContain('role="status"');
    expect(html).not.toContain(m.visibilityOnGround);
  });
});
