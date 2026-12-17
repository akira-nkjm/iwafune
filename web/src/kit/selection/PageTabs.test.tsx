import { renderToStaticMarkup } from "react-dom/server";
import { StaticRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { PageTabs } from "./PageTabs";

const html = (tabs: Parameters<typeof PageTabs>[0]["tabs"]) =>
  renderToStaticMarkup(
    <StaticRouter location="/catalog?view=tree">
      <PageTabs tabs={tabs} />
    </StaticRouter>,
  );

describe("PageTabs の aria-current", () => {
  it("検索部分で切り替えるタブ（同じパス）は、選ばれている 1 つだけに付ける", () => {
    const out = html([
      { to: "/catalog?view=tree", label: "ツリー", active: true },
      { to: "/catalog?view=list", label: "一覧", active: false },
    ]);
    expect(out.match(/aria-current="page"/g)).toHaveLength(1);
    expect(out).toMatch(/aria-current="page"[^>]*>ツリー/);
  });

  it("active を渡さないタブは、道筋で決める", () => {
    const out = html([
      { to: "/catalog", label: "カタログ" },
      { to: "/parts", label: "部品" },
    ]);
    expect(out.match(/aria-current="page"/g)).toHaveLength(1);
    expect(out).toMatch(/aria-current="page"[^>]*>カタログ/);
  });
});
