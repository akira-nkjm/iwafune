import { expect, type Locator } from "@playwright/test";
import type { AnalysisRunResult } from "../src/api/gen/AnalysisRunResult";
import { test } from "./fixtures";

test.use({ viewport: { width: 1400, height: 900 }, locale: "en-US" });

async function expectTablesToFit(main: Locator) {
  const tables = main.getByRole("table");
  await expect(tables.first()).toBeVisible();
  const overflow = await tables.evaluateAll((elements) =>
    elements.map((table) => {
      const scroller = table.parentElement;
      return scroller ? scroller.scrollWidth - scroller.clientWidth : 0;
    }),
  );
  expect(overflow).toEqual(overflow.map(() => 0));
}

/** 指定した列（0 始まり）の見出しと値が、どれも 1 行に収まっている */
async function expectColumnsOnOneLine(table: Locator, columns: number[]) {
  const wrapped = await table.evaluate(
    (element, indexes) =>
      [...(element as HTMLTableElement).rows].flatMap((row) =>
        indexes.flatMap((index) => {
          const cell = row.cells[index];
          if (!cell) return [];
          const text = document.createRange();
          text.selectNodeContents(cell);
          const lineHeight = Number.parseFloat(getComputedStyle(cell).lineHeight);
          return text.getBoundingClientRect().height > lineHeight * 1.5 ? [cell.textContent] : [];
        }),
      ),
    columns,
  );
  expect(wrapped).toEqual([]);
}

test("project, phase, maneuver, orbit and ground station tables fit at 1400 px", async ({
  page,
  gui,
}) => {
  for (const path of [
    "/conditions/phases",
    "/project/defs",
    "/project/sources",
    "/conditions/orbit",
    "/conditions/ground",
    "/systems/propulsion",
  ]) {
    await test.step(path, async () => {
      await gui.open(gui.sidebar.locator(`a[href="${path}"]`));
      if (path === "/systems/propulsion") {
        await gui.main.getByRole("link", { name: "Maneuvers", exact: false }).click();
        await expect(gui.main.getByRole("button", { name: "Add maneuver" })).toBeVisible();
      }
      await page.evaluate(() => document.fonts.ready);
      await expectTablesToFit(gui.main);
      if (path === "/project/defs") {
        // 属性の並び（設計の読み込みのあとに出る）が幅を取っても、記号・次元・対応・倍率の列は折り返さない
        await expect(gui.main.getByRole("table")).toContainText("absorptivity, antenna_gain");
        await expectColumnsOnOneLine(gui.main.getByRole("table"), [0, 1, 2, 3]);
        for (const tab of ["Attributes", "Kinds"]) {
          await gui.main.getByRole("link", { name: new RegExp(`^${tab}`) }).click();
          await expect(
            gui.main.getByRole("columnheader", { name: "ID", exact: true }),
          ).toBeVisible();
          await expectTablesToFit(gui.main);
          await expectColumnsOnOneLine(gui.main.getByRole("table"), [0]);
        }
      }
    });
  }
});

test("expanded spectra stay inside the parent table and dose columns use API order", async ({
  page,
  gui,
}) => {
  // 配布データが無い環境でも同じ形の応答で表示を検査する。実際の列順は Rust の型で検査する。
  const examples = {
    "orbit.trapped_flux": {
      output: {
        cases: [
          {
            epoch_year: 1964,
            field: "Jensen & Cain 1960",
            l_max: 1.5,
            l_min: 1.2,
            model: "ap8min",
            samples_without_l: 0,
            solar: "minimum",
            species: "proton",
            spectrum: [
              {
                energy_mev: 0.1,
                fluence: 1e18,
                mean_flux: 1e8,
                peak_flux: 1e9,
                time_fraction: 0.5,
              },
            ],
          },
        ],
      },
      table_columns: {
        "/cases": [
          "species",
          "solar",
          "model",
          "field",
          "epoch_year",
          "spectrum",
          "samples_without_l",
          "l_min",
          "l_max",
        ],
        "/cases/0/spectrum": ["energy_mev", "mean_flux", "peak_flux", "fluence", "time_fraction"],
      },
    },
    "orbit.trapped_dose": {
      output: {
        cases: [
          {
            electron_model: "ae8min",
            proton_model: "ap8min",
            solar: "minimum",
            table: [
              { bremsstrahlung: 0.1, electrons: 0.2, protons: 0.3, shielding: 0.002, total: 0.6 },
            ],
          },
        ],
      },
      table_columns: {
        "/cases": ["solar", "proton_model", "electron_model", "table"],
        "/cases/0/table": ["shielding", "protons", "electrons", "bremsstrahlung", "total"],
      },
    },
  } satisfies Record<string, Pick<AnalysisRunResult, "output" | "table_columns">>;

  for (const [id, example] of Object.entries(examples)) {
    await page.route(`**/api/v1/analyses/${id}`, async (route) => {
      // page.request はブラウザーと違い Origin を付けず、Cookie だけの要求はサーバーの Origin 検査で 403 になる。
      // ブラウザーが送った Origin を同じように付ける。
      const url = route.request().url();
      const response = await page.request.post(url, {
        data: route.request().postDataJSON(),
        headers: { origin: new URL(url).origin },
        timeout: 90_000,
      });
      const result: AnalysisRunResult = await response.json();
      await route.fulfill(
        result.status === "missing_inputs"
          ? { response, json: { ...result, ...example, status: "ok", missing: [] } }
          : { response },
      );
    });
  }
  await gui.open(gui.sidebar.locator('a[href="/conditions/orbit"]'));

  const flux = gui.main.locator("section").filter({
    has: page.getByRole("heading", { name: "Trapped particle flux and fluence", exact: true }),
  });
  await flux.getByText("View data", { exact: true }).click();
  await flux.getByRole("button", { name: "Show breakdown" }).first().click();
  const spectrum = flux
    .getByRole("table")
    .filter({
      has: page.getByRole("columnheader", { name: "Orbit-averaged flux", exact: true }),
    })
    .last();
  await expect(spectrum).toBeVisible();
  const clipped = await spectrum.evaluate((table) => {
    const bounds = table.closest("td")?.closest("table")?.parentElement;
    if (!bounds) throw new Error("Expected a nested table");
    return table.getBoundingClientRect().right - bounds.getBoundingClientRect().right;
  });
  expect(clipped).toBeLessThanOrEqual(0);

  const dose = gui.main.locator("section").filter({
    has: page.getByRole("heading", {
      name: "Trapped particle dose versus shielding depth",
      exact: true,
    }),
  });
  await dose.getByText("View data", { exact: true }).click();
  await dose.getByRole("button", { name: "Show breakdown" }).first().click();
  const doseTable = dose
    .getByRole("table")
    .filter({
      has: page.getByRole("columnheader", { name: "Shielding thickness", exact: true }),
    })
    .last();
  await expect(doseTable.getByRole("columnheader").first()).toHaveText("Shielding thickness");
});

test("power values and units share a line at 900 px", async ({ page, gui }) => {
  await page.setViewportSize({ width: 900, height: 900 });
  await gui.open(gui.sidebar.locator('a[href="/systems/power"]'));
  const power = gui.main.getByRole("table").getByText("18.7 W", { exact: true }).first();
  await expect(power).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  const lines = await power.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    return new Set(Array.from(range.getClientRects(), (rect) => rect.top)).size;
  });
  expect(lines).toBe(1);
});

test("a sentence on an Overview card wraps inside the card instead of being cut off", async ({
  page,
  gui,
}) => {
  const value = gui.main.getByText(/^\d+ nodes? needs? attention$/);
  // 列の幅が変わっても（最小は 230px）切れない
  for (const width of [1440, 1280, 1024]) {
    await page.setViewportSize({ width, height: 900 });
    await expect(value).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    const cut = await value.evaluate((element) => {
      const text = document.createRange();
      text.selectNodeContents(element);
      const inner = text.getBoundingClientRect();
      const card = element.closest("button")?.getBoundingClientRect();
      if (!card) throw new Error("the value is not on a card");
      return {
        right: inner.right > card.right + 0.5,
        bottom: inner.bottom > card.bottom + 0.5,
      };
    });
    expect(cut, `${width}px`).toEqual({ right: false, bottom: false });
  }
});
