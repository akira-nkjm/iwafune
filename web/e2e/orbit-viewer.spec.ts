import { expect, type Page } from "@playwright/test";
import type { MissingInput } from "../src/api/gen/MissingInput";
import type { OrbitView } from "../src/api/gen/OrbitView";
import { test } from "./fixtures";
import { drag, pointIn } from "./mouse";

test.use({ viewport: { width: 1400, height: 900 }, locale: "en-US" });

// 軌道ビューアは、デモの全フェーズの軌道を作ってから描く（デバッグビルドの CLI では時間がかかる）。
const loaded = { timeout: 90_000 };

const horizontalOverflow = (page: Page) =>
  page.evaluate(() => {
    const root = document.documentElement;
    return Math.max(root.scrollWidth, document.body.scrollWidth) - root.clientWidth;
  });

test("the orbit viewer lists the phases, switches to the ground track and moves the time", async ({
  page,
  gui,
  project,
}) => {
  await gui.open(gui.sidebar.locator('a[href="/conditions/orbit"]'));
  await gui.main.getByRole("link", { name: "Viewer", exact: true }).click();
  await expect.poll(() => new URL(page.url()).pathname).toBe("/conditions/orbit/viewer");

  // フェーズの一覧: 描くスイッチと、時刻を動かすフェーズを選ぶボタンがフェーズごとにある。
  const phases = gui.main.getByRole("list", { name: "Phases" });
  await expect(phases).toBeVisible(loaded);
  const toggles = phases.getByRole("switch");
  await expect(toggles.first()).toBeVisible(loaded);
  expect(await toggles.count()).toBeGreaterThan(0);
  expect(await phases.getByRole("button", { name: /^Move the time of / }).count()).toBe(
    await toggles.count(),
  );

  // 行は名前のほか、値の所を押しても時刻を動かすフェーズに選べる。描くスイッチは、押しても選ぶフェーズを変えない。
  const pickRow = phases.getByRole("button", { name: /^Move the time of / }).nth(1);
  // 行はボタンを直に含む項目（中心天体のまとまりの項目も、中のボタンを含む）
  const row = phases.getByRole("list").getByRole("listitem").nth(1);
  await expect(pickRow).toHaveAttribute("aria-pressed", "false");
  await row.getByRole("switch").click();
  await expect(row.getByRole("switch")).toHaveAttribute("aria-checked", "false");
  await expect(pickRow).toHaveAttribute("aria-pressed", "false");
  const box = await row.boundingBox();
  if (!box) throw new Error("the phase row has no box");
  await page.mouse.click(box.x + box.width / 2, box.y + box.height - 12);
  await expect(pickRow).toHaveAttribute("aria-pressed", "true");
  await expect(row.getByRole("switch")).toHaveAttribute("aria-checked", "true");
  await phases
    .getByRole("button", { name: /^Move the time of / })
    .first()
    .click();

  // デモのマヌーバは日付が無いので、描かない旨を添えて一覧の下に挙げる。
  await expect(gui.main.getByTestId("undated-maneuvers")).toContainText("Orbit raise");

  // 3D が初めの表示: 場面（canvas）と視点の操作。
  await expect(gui.main.getByTestId("orbit-3d").locator("canvas")).toBeVisible(loaded);
  await expect(gui.main.getByTestId("view-cube-controls").getByRole("button")).toHaveCount(2);

  // 地上軌跡に切り替える: 地図と直下点、海岸線と、その出典の注記。
  await gui.main.getByRole("radio", { name: "Ground track" }).click();
  const map = gui.main.getByTestId("ground-track-map");
  await expect(map).toBeVisible();
  await expect(map.getByTestId("coastline")).toBeVisible();
  await expect(gui.main.getByText("Natural Earth", { exact: false })).toBeVisible();
  const point = gui.main.getByTestId("sub-satellite-point");
  await expect(point).toBeVisible();

  // 時刻のスライダーを端まで動かすと、読み出しの経過と直下点の位置が変わる。
  const slider = gui.main.getByRole("slider", { name: "Time from the start of the phase" });
  const readout = gui.main.getByTestId("viewer-readout");
  await expect(readout).toBeVisible();
  const date = readout.getByTestId("viewer-date");
  await expect(date).toBeVisible();
  const originalDate = await date.textContent();
  const elapsedBefore = (await readout.textContent()) ?? "";
  const xBefore = await point.getAttribute("cx");
  await slider.focus();
  await slider.press("End");
  await expect(readout).not.toHaveText(elapsedBefore);
  await expect(date).not.toHaveText(originalDate ?? "");
  await expect(point).not.toHaveAttribute("cx", xBefore ?? "");
  await slider.press("Home");
  await expect(readout).toHaveText(elapsedBefore);

  // マウスでつまみを引いても、時刻と直下点が動く。
  const [left, middle] = [await pointIn(slider, 0), await pointIn(slider)];
  await drag(page, { x: left.x + 6, y: left.y }, { x: middle.x - left.x, y: 0 });
  await expect(readout).not.toHaveText(elapsedBefore);
  await expect(point).not.toHaveAttribute("cx", xBefore ?? "");
  await slider.press("Home");
  await expect(readout).toHaveText(elapsedBefore);

  // 描くフェーズをすべて外すと案内が出て、1 つ戻すと地図に戻る。
  for (const toggle of await toggles.all()) {
    if ((await toggle.getAttribute("aria-checked")) === "true") await toggle.click();
  }
  await expect(
    gui.main.getByText("Choose a phase to draw.", { exact: true }).first(),
  ).toBeVisible();
  await toggles.first().click();
  await expect(map).toBeVisible();

  // API から局が見える時刻を選び、地図と読み出しを確かめる。
  const view = JSON.parse(project.cli("orbit", "view", "--json")) as OrbitView;
  const contact = view.phases.flatMap((phase) =>
    (phase.earth_overlay?.visibility ?? []).flatMap((station) =>
      station.intervals.map((interval) => ({ phase, station, interval })),
    ),
  )[0];
  if (!contact?.phase.path || !contact.phase.name) throw new Error("Demo contact is missing");
  const station = view.stations.find((s) => s.id === contact.station.station_id);
  if (!station) throw new Error("Demo station is missing");
  await phases.getByRole("button", { name: `Move the time of ${contact.phase.name}` }).click();
  const target = (contact.interval.start_s + contact.interval.end_s) / 2;
  await slider.fill(String(target));
  await expect(readout.getByTestId("viewer-visible-stations")).toContainText(station.name);
  await expect(map.getByTestId("station-visibility").locator("polyline").first()).toBeVisible();
  // 図に出すもののメニューは、選んでも閉じないので続けて切り替えられる。
  await gui.main.getByRole("button", { name: "Show in the drawing" }).click();
  const footprint = page.getByRole("menuitemcheckbox", { name: "Visibility footprint" });
  await expect(footprint).not.toBeChecked();
  await footprint.click();
  await page.getByRole("menuitemcheckbox", { name: "Stations and visibility" }).click();
  // メニューが開いている間、図は支援技術から隠れる（役割で引けない）ので、閉じてから確かめる。
  await page.keyboard.press("Escape");
  await expect(map.getByTestId("visibility-footprint").first()).toBeVisible();
  await expect(map.getByTestId("station-visibility")).toHaveCount(0);

  // 慣性系の 3D に戻し、同じ座標系を平面でも描ける。
  await gui.main.getByRole("radio", { name: "Inertial", exact: true }).click();
  await expect(gui.main.getByTestId("orbit-3d").locator("canvas")).toBeVisible();
  await gui.main.getByRole("radio", { name: "Plane", exact: true }).click();
  await expect(gui.main.getByTestId("inertial-plane")).toBeVisible();
  await expect(gui.main.getByTestId("inertial-satellite")).toBeVisible();
});

// デモは地球まわりの軌道だけなので、太陽–地球の回転座標系が 1 つ出る。切り替えて平面と 3D で描く。
test("a phase drawn with missing inputs is chosen from the text of the missing-input list", async ({
  page,
  gui,
}) => {
  // デモには「描けるが不足入力が残る」フェーズが無いので、応答の 2 番目のフェーズに不足入力を足す。
  const missing: MissingInput = {
    part: "BAT",
    path: "BAT.capacity",
    target: { kind: "modes" },
    reason: "needed by the test",
    fixes: [
      {
        kind: "set_value",
        path: "BAT.capacity",
        target: { target: "attr", part: "BAT", attr: "capacity", state: null },
        dimension: null,
        command: 'fune set BAT.capacity "<value>"',
        catalog: null,
        example: null,
        choices: [],
      },
    ],
  };
  await page.route("**/api/v1/orbit/view", async (route) => {
    const url = route.request().url();
    const response = await page.request.get(url, {
      headers: { origin: new URL(url).origin },
      timeout: 90_000,
    });
    const view: OrbitView = await response.json();
    const phases = view.phases.map((p, i) => (i === 1 ? { ...p, missing: [missing] } : p));
    await route.fulfill({ response, json: { ...view, phases } });
  });
  await gui.open(gui.sidebar.locator('a[href="/conditions/orbit"]'));
  await gui.main.getByRole("link", { name: "Viewer", exact: true }).click();
  const phases = gui.main.getByRole("list", { name: "Phases" });
  await expect(phases).toBeVisible(loaded);
  const row = phases.getByRole("list").getByRole("listitem").nth(1);
  const pick = row.getByRole("button", { name: /^Move the time of / });

  // 直し方のボタンは押せて、フェーズは選ばれない。
  await row.getByRole("button", { name: "Enter value" }).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(pick).toHaveAttribute("aria-pressed", "false");

  // 文字の所を押すと、行のほかの所と同じくフェーズが選ばれる。
  const reason = await row.getByText(missing.reason).boundingBox();
  if (!reason) throw new Error("the missing input has no box");
  await page.mouse.click(reason.x + reason.width / 2, reason.y + reason.height / 2);
  await expect(pick).toHaveAttribute("aria-pressed", "true");

  // リンクはそのまま開く。
  await row.getByRole("link", { name: missing.path }).click();
  await expect.poll(() => new URL(page.url()).pathname).toBe("/design/modes");
});

test("the orbit viewer draws the Sun-Earth rotating frame as a plane and in 3D", async ({
  page,
  gui,
}) => {
  await gui.open(gui.sidebar.locator('a[href="/conditions/orbit"]'));
  await gui.main.getByRole("link", { name: "Viewer", exact: true }).click();
  await expect.poll(() => new URL(page.url()).pathname).toBe("/conditions/orbit/viewer");
  await expect(gui.main.getByRole("list", { name: "Phases" })).toBeVisible(loaded);

  await gui.main.getByRole("radio", { name: "Sun–Earth fixed", exact: true }).click();
  const plane = gui.main.getByTestId("rotating-plane");
  await expect(plane).toBeVisible(loaded);
  // 描く区間の軌跡・原点・太陽の向き・衛星。軸は x と y。
  await expect(plane.getByTestId("rotating-path").first()).toBeVisible();
  await expect(plane.getByTestId("rotating-satellite")).toBeVisible();
  await expect(plane.getByTestId("rotating-partner")).toHaveText("Sun");
  await expect(gui.main.getByTestId("rotating-caption")).toContainText("Sun–Earth rotating frame");
  await expect(gui.main.getByTestId("rotating-caption")).toContainText("−x");
  // 周期的な軌道は 1 周期だけの注記。
  await expect(gui.main.getByTestId("rotating-one-period")).toBeVisible();
  // 月の軌道を図に出すと、窓もその軌道を収める。
  await expect(plane.getByTestId("rotating-ring")).toHaveCount(0);
  const moonOrbit = async () => {
    await gui.main.getByRole("button", { name: "Show in the drawing" }).click();
    await page.getByRole("menuitemcheckbox", { name: "Orbit of the Moon" }).click();
    await page.keyboard.press("Escape");
  };
  await moonOrbit();
  await expect(plane.getByTestId("rotating-ring")).toBeVisible();

  // 月は時刻の位置に描き、窓の中にあるので名前が出る。
  await expect(plane.getByTestId("rotating-body")).toHaveCount(1);
  await expect(plane.getByText("Moon", { exact: true })).toBeVisible();

  // ドラッグすると中身が指についてくる。ホームポジションで戻る。
  const satellite = plane.getByTestId("rotating-satellite");
  const x0 = Number(await satellite.getAttribute("cx"));
  const home = gui.main.getByRole("button", { name: /^Home view/ });
  await expect(home).toBeDisabled();
  await drag(page, await pointIn(plane, 0.6, 0.7), { x: 60, y: 0 });
  await expect
    .poll(async () => Number(await satellite.getAttribute("cx")))
    .toBeGreaterThan(x0 + 20);
  await home.click();
  await expect(satellite).toHaveAttribute("cx", `${x0}`);
  // Ctrl + ホイールで拡大すると、月は窓の外へ出て名前が消える（ページは拡大もスクロールもしない）。
  const at = await pointIn(plane, 0.55, 0.45);
  await page.mouse.move(at.x, at.y);
  await page.keyboard.down("Control");
  for (let i = 0; i < 12; i++) await page.mouse.wheel(0, -100);
  await page.keyboard.up("Control");
  await expect(plane.getByText("Moon", { exact: true })).toHaveCount(0);
  await home.click();
  await expect(plane.getByText("Moon", { exact: true })).toBeVisible();
  // 拡大したまま図の範囲を替えて戻すと、前の拡大ではなく合わせた窓になる。
  await gui.main.getByRole("button", { name: "Zoom in", exact: true }).click();
  await expect(home).toBeEnabled();
  await moonOrbit();
  await expect(home).toBeDisabled();
  await moonOrbit();
  await expect(home).toBeDisabled();
  await expect(satellite).toHaveAttribute("cx", `${x0}`);

  // 同じ座標系を 3D で。
  await gui.main.getByRole("radio", { name: "3D", exact: true }).click();
  await expect(gui.main.getByTestId("orbit-3d").locator("canvas")).toBeVisible(loaded);
  await expect(plane).toHaveCount(0);
  const names = gui.main.getByTestId("orbit-3d").getByTestId("scene-name");
  await expect(names.filter({ hasText: "Moon" })).toHaveCount(1);
  await expect(names.filter({ hasText: "Earth" })).toHaveCount(1);

  // 右下は機体の面のキューブではなく、座標系の軸。載せると向きを説明する（北は公転面の北）。
  const scene = gui.main.getByTestId("orbit-3d");
  const box = await scene.boundingBox();
  if (!box) throw new Error("the scene has no box");
  await expect(async () => {
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.move(box.x + box.width - 101, box.y + box.height - 64 - 33);
    await expect(scene.locator("canvas")).toHaveAttribute(
      "title",
      /north of the orbital plane of the Earth/,
      { timeout: 1000 },
    );
  }).toPass({ timeout: 15_000 });

  // 3D・地上軌跡に戻せる。
  await gui.main.getByRole("radio", { name: "Ground track" }).click();
  await expect(gui.main.getByTestId("ground-track-map")).toBeVisible();
});

// 日付つきの惑星間遷移（地球 → 火星）のフェーズを足すと、太陽が中心のフレームができる。切り替えて黄道面と 3D で描く。
test("the orbit viewer draws a dated interplanetary transfer in the heliocentric view", async ({
  page,
  gui,
  project,
}) => {
  project.cli(
    "maneuver",
    "add",
    "MV_MARS",
    "--category",
    "insertion",
    "--method",
    "impulsive",
    "--body",
    "mars",
    "--perigee-altitude",
    "300 km",
    "--depart",
    "2028-12-10T00:00:00Z",
    "--arrive",
    "2029-09-25T00:00:00Z",
  );
  project.cli("phase", "add", "CRUISE", "--order", "5");
  project.cli("phase", "set-field", "CRUISE", "orbit.maneuver", "MV_MARS");
  project.cli("phase", "set-field", "CRUISE", "orbit.source", "transfer");

  await gui.open(gui.sidebar.locator('a[href="/conditions/orbit"]'));
  await gui.main.getByRole("link", { name: "Viewer", exact: true }).click();
  await expect.poll(() => new URL(page.url()).pathname).toBe("/conditions/orbit/viewer");
  await expect(gui.main.getByRole("list", { name: "Phases" })).toBeVisible(loaded);

  // 一覧は中心天体ごとに分かれる。地球を描いている間、遷移のフェーズに描くスイッチは無く、選ぶと太陽中心の図になる。
  await expect(gui.main.getByTestId("phase-group")).toHaveCount(2);
  const cruise = gui.main.getByRole("list", { name: "Central body: Sun" });
  await expect(cruise.getByRole("switch")).toHaveCount(0);
  await cruise.getByRole("button", { name: /^Move the time of / }).click();
  await expect(cruise.getByRole("switch")).toHaveCount(1);

  // 黄道面: 太陽・惑星の名前と輪・遷移の軌跡・出発と到着の印・宇宙機。
  const plane = gui.main.getByTestId("helio-plane");
  await expect(plane).toBeVisible(loaded);
  await expect(plane.getByText("Sun", { exact: true })).toBeVisible();
  await expect(plane.getByText("Earth", { exact: true })).toBeVisible();
  await expect(plane.getByText("Mars", { exact: true })).toBeVisible();
  await expect(plane.getByTestId("helio-path")).toHaveCount(1);
  await expect(plane.getByTestId("helio-ring").first()).toBeVisible();
  await expect(plane.getByTestId("helio-mark")).toHaveCount(2);
  await expect(plane.getByText("MV_MARS: departure from Earth")).toBeVisible();
  await expect(plane.getByText("MV_MARS: arrival at Mars")).toBeVisible();
  await expect(plane.getByTestId("helio-satellite")).toBeVisible();
  // 地球への見通しの線と、その読み出し。
  await expect(plane.getByTestId("sight-line")).toHaveAttribute("data-blocked", "false");
  await expect(gui.main.getByTestId("viewer-earth-sight")).toHaveText("Clear");
  // 長い項目名があっても、読み出しの値の列は潰れない。
  const value = await gui.main.getByTestId("viewer-readout").locator("dd").first().boundingBox();
  expect(value?.width).toBeGreaterThan(100);
  // 遷移のフェーズにはマヌーバの一覧。
  await expect(gui.main.getByTestId("phase-maneuvers")).toContainText("MV_MARS");

  // 時刻を動かすと宇宙機が動く。
  const slider = gui.main.getByRole("slider", { name: "Time from the start of the phase" });
  const before = await plane.getByTestId("helio-satellite").getAttribute("cx");
  await slider.focus();
  await slider.press("End");
  await expect(plane.getByTestId("helio-satellite")).not.toHaveAttribute("cx", before ?? "");

  // 同じ図を 3D で。
  await gui.main.getByRole("radio", { name: "3D", exact: true }).click();
  await expect(gui.main.getByTestId("orbit-3d").locator("canvas")).toBeVisible(loaded);
  await expect(plane).toHaveCount(0);
  // 軌跡が届く範囲の惑星を全部出すので（内側の惑星も入る）、名前ごとに確かめる。
  for (const body of ["Sun", "Earth", "Mars"]) {
    await expect(
      gui.main.getByTestId("orbit-3d").getByTestId("scene-name").getByText(body, { exact: true }),
    ).toHaveCount(1);
  }

  // 地球まわりのフェーズを選ぶと、地球中心の図に戻る。
  await gui.main
    .getByRole("list", { name: "Central body: Earth" })
    .getByRole("button", { name: /^Move the time of / })
    .first()
    .click();
  await expect(gui.main.getByRole("radio", { name: "Ground track" })).toBeVisible();
});

for (const width of [1400, 900]) {
  test(`the orbit viewer fits the document width at ${width} px`, async ({ page, gui }) => {
    await page.setViewportSize({ width, height: 900 });
    await gui.open(gui.sidebar.locator('a[href="/conditions/orbit"]'));
    await gui.main.getByRole("link", { name: "Viewer", exact: true }).click();
    await expect.poll(() => new URL(page.url()).pathname).toBe("/conditions/orbit/viewer");
    await expect(gui.main.getByTestId("orbit-3d").locator("canvas")).toBeVisible(loaded);
    await page.evaluate(() => document.fonts.ready);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await gui.main.getByRole("radio", { name: "Ground track" }).click();
    await expect(gui.main.getByTestId("ground-track-map")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await gui.main.getByRole("radio", { name: "Sun–Earth fixed", exact: true }).click();
    await expect(gui.main.getByTestId("rotating-plane")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
}

for (const [width, height] of [
  [1440, 900],
  [1024, 700],
] as const) {
  test(`the drawing and the time control share the window at ${width} x ${height}`, async ({
    page,
    gui,
  }) => {
    await page.setViewportSize({ width, height });
    await gui.open(gui.sidebar.locator('a[href="/conditions/orbit"]'));
    await gui.main.getByRole("link", { name: "Viewer", exact: true }).click();
    await expect(gui.main.getByTestId("orbit-3d")).toBeVisible(loaded);
    for (const [view, drawing] of [
      ["Inertial", "orbit-3d"],
      ["Ground track", "ground-track-map"],
      ["Sun–Earth fixed", "rotating-plane"],
    ] as const) {
      await gui.main.getByRole("radio", { name: view, exact: true }).first().click();
      // スクロールせずに、図の全体と、再生・スライダーが見える
      await expect(gui.main.getByTestId(drawing)).toBeInViewport({ ratio: 1 });
      await expect(gui.main.getByRole("button", { name: "Play", exact: true })).toBeInViewport({
        ratio: 1,
      });
      await expect(gui.main.getByRole("slider")).toBeInViewport({ ratio: 1 });
    }
  });
}

test("in a narrow window the phase list opens over the drawing", async ({ page, gui }) => {
  await page.setViewportSize({ width: 1024, height: 700 });
  await gui.open(gui.sidebar.locator('a[href="/conditions/orbit"]'));
  await gui.main.getByRole("link", { name: "Viewer", exact: true }).click();
  await expect(gui.main.getByTestId("orbit-3d")).toBeVisible(loaded);
  const phases = gui.main.getByRole("list", { name: "Phases" });
  const opener = gui.main.getByRole("button", { name: "Phases", exact: true });
  await expect(phases).toBeHidden();

  // キーボードで開き、Escape で閉じると、開いたボタンに戻る。
  await opener.press("Enter");
  await expect(phases).toBeVisible();
  await expect(gui.main.getByTestId("viewer-readout")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(phases).toBeHidden();
  await expect(opener).toBeFocused();

  // 閉じるボタンでも閉じられる。
  await opener.click();
  await gui.main
    .getByRole("complementary", { name: "Phases" })
    .getByRole("button", { name: "Close" })
    .click();
  await expect(phases).toBeHidden();

  // フェーズを選ぶと閉じて、図が見える。
  await opener.click();
  await phases
    .getByRole("button", { name: /^Move the time of / })
    .last()
    .click();
  await expect(phases).toBeHidden();
  await opener.click();
  await expect(phases.getByRole("button", { pressed: true })).toHaveCount(1);
});
