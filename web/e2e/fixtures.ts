import { test as base, expect, type Locator, type Page, type Request } from "@playwright/test";
import { type Project, withProject } from "./project";

type Gui = {
  sidebar: Locator;
  main: Locator;
  open(link: Locator): Promise<void>;
  /** 読み込みと送信中の要求が終わるまで待つ（読み直す前など、要求を途中で切らないように） */
  settled(): Promise<void>;
};

export const test = base.extend<{ gui: Gui }, { project: Project }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright のフィクスチャーは引数の分割代入が必要。
  project: [async ({}, use) => withProject(use), { scope: "worker" }],
  gui: async ({ page, project }, use) => {
    const pending = new Set<Request>();
    const failures: string[] = [];
    const isApi = (url: string) => new URL(url).pathname.startsWith("/api/");
    page.on("request", (r) => {
      if (isApi(r.url())) pending.add(r);
    });
    page.on("requestfinished", (r) => pending.delete(r));
    page.on("requestfailed", (r) => {
      if (pending.delete(r)) failures.push(`${r.method()} ${r.url()}: ${r.failure()?.errorText}`);
    });
    // 画面が決めた経路として扱う 409 は数えない: 確定前の検査（POST /ops。設計の revision が古いときに読み直してやり直す）と、
    // 形状ファイルの保存（POST /shapes/…。同じ名前の違うファイルがあり、置き換えるかを尋ねる）
    const isExpectedConflict = (r: { status(): number; url(): string; request(): Request }) =>
      r.status() === 409 &&
      r.request().method() === "POST" &&
      /\/api\/v1\/(ops|shapes\/[^/]+)$/.test(new URL(r.url()).pathname);
    page.on("response", (r) => {
      if (isApi(r.url()) && r.status() >= 400 && !isExpectedConflict(r))
        failures.push(`${r.request().method()} ${r.url()}: ${r.status()}`);
    });
    page.on("pageerror", (e) => failures.push(e.message));

    await page.goto(project.url);
    const sidebar = page.locator("#app-sidebar").getByRole("navigation");
    const main = page.getByRole("main");
    // デバッグビルドの CLI では重い解析（トータルドーズなど）が 20 秒ほどかかるので、読み込みの待ちは長めにする。
    const loaded = { timeout: 90_000 };
    const settled = async () => {
      await expect(page.getByTestId("route-error")).toHaveCount(0);
      await expect(main.getByRole("heading", { level: 1 })).toBeVisible(loaded);
      await expect(main.locator("[data-slot=skeleton], [aria-busy=true]")).toHaveCount(0, loaded);
      await expect.poll(() => [...pending].map((r) => r.url()), loaded).toEqual([]);
      await expect(main.locator("[data-slot=skeleton], [aria-busy=true]")).toHaveCount(0, loaded);
      await expect(page.getByTestId("route-error")).toHaveCount(0);
      expect(failures).toEqual([]);
    };
    const open = async (link: Locator) => {
      await expect(link).toHaveAttribute("href", /./);
      const href = await link.getAttribute("href");
      if (!href) throw new Error("Sidebar link has no destination");
      await link.click();
      await expect.poll(() => new URL(page.url()).pathname).toBe(href);
      await expect(link).toHaveAttribute("aria-current", "page");
      await settled();
    };
    await use({ sidebar, main, open, settled });
    // 最後の `settled()` のあと、テストの終わりまでに起きたエラーも見逃さない
    expect(failures).toEqual([]);
  },
});

export async function expectInViewport(locator: Locator, page: Page) {
  await expect(locator).toBeInViewport({ ratio: 1 });
  const box = await locator.boundingBox();
  const viewport = page.viewportSize();
  if (!box || !viewport) throw new Error("Expected a visible element and a fixed viewport");
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.y).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
  expect(box.y + box.height).toBeLessThanOrEqual(viewport.height);
}
