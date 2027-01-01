import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { getT, setLang } from "@/i18n";
import { bodyAt, fixture, mountAt } from "@/test/fixture";
import { Layout3D } from "./Layout3D";
import type { SceneEdit } from "./Scene3D";
import { DEFAULT_STRUCTURE_OPACITY } from "./scene";

const state = vi.hoisted(() => ({
  axes: true,
  opacity: 0.3,
  selected: null as string | null,
  hidden: new Set<string>() as ReadonlySet<string>,
  helpers: null as Record<string, boolean> | null,
  focus: undefined as unknown,
  home: 0,
  browser: vi.fn(),
  toggle: (_value: boolean) => {},
  slide: (_value: number) => {},
  scene: vi.fn(),
  placeBody: vi.fn((..._args: unknown[]) => Promise.resolve()),
  placement: vi.fn(),
}));
// 形状ファイルの読み込みはここでは見ない（API を使わない描画なので QueryClient が無い）
vi.mock("./ShapeFileSection", () => ({ ShapeFileSection: () => null }));
vi.mock("./use-shape-files", () => ({
  useShapeFiles: () => ({ shapes: new Map(), notices: [], any: false }),
}));
vi.mock("react", async (original) => ({
  ...(await original<typeof import("react")>()),
  useState: (initial: unknown) => {
    if (initial === false)
      return [
        state.axes,
        (v: boolean) => {
          state.axes = v;
        },
      ];
    if (initial === 0.3)
      return [
        state.opacity,
        (v: number) => {
          state.opacity = v;
        },
      ];
    if (initial === null)
      return [
        state.selected,
        (v: string | null) => {
          state.selected = v;
        },
      ];
    if (initial instanceof Set)
      return [
        state.hidden,
        (v: ReadonlySet<string>) => {
          state.hidden = v;
        },
      ];
    if (initial && typeof initial === "object" && "grid" in initial)
      return [
        state.helpers ?? initial,
        (v: Record<string, boolean>) => {
          state.helpers = v;
        },
      ];
    if (initial === 0)
      return [
        state.home,
        (v: unknown) => {
          state.home = typeof v === "function" ? v(state.home) : (v as number);
        },
      ];
    if (initial === undefined)
      return [
        state.focus,
        (v: unknown) => {
          state.focus = typeof v === "function" ? v(state.focus) : v;
        },
      ];
    return [initial, vi.fn()];
  },
}));
vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));
vi.mock("@/api/ops", () => ({
  usePlaceBody: () => ({ mutateAsync: state.placeBody }),
  useAfterPartsReload: () => (_configuration: string | null, then: () => void) => then(),
}));
vi.mock("@/features/components/detail/PlacementSection", () => ({
  PlacementSection: (props: unknown) => {
    state.placement(props);
    return null;
  },
}));
vi.mock("@/kit/selection/Switch", () => ({
  Switch: ({ onChange, children }: { onChange: typeof state.toggle; children: string }) => {
    state.toggle = onChange;
    return <button type="button">{children}</button>;
  },
}));
vi.mock("@/kit/forms/RangeInput", () => ({
  RangeInput: ({ onChange }: { onChange: typeof state.slide }) => {
    state.slide = onChange;
    return null;
  },
}));
vi.mock("./LayoutBrowser", () => ({
  LayoutBrowser: (props: unknown) => {
    state.browser(props);
    return null;
  },
}));
vi.mock("./Scene3D", () => ({
  Scene3D: (props: unknown) => {
    state.scene(props);
    return null;
  },
}));

const design = {
  ...fixture,
  parts: [
    {
      ...fixture.parts[0]!,
      system: "structure" as const,
      mount: mountAt(""),
      body: bodyAt([0, 0, 0], [1, 0, 0, 0]),
    },
  ],
};
const render = (configuration?: string) =>
  renderToStaticMarkup(
    <Layout3D variant="placement" design={design} com={null} configuration={configuration} />,
  );

beforeEach(() => {
  state.axes = true;
  state.opacity = DEFAULT_STRUCTURE_OPACITY;
  state.selected = null;
  state.hidden = new Set();
  state.helpers = null;
  state.focus = undefined;
  state.home = 0;
  state.scene.mockClear();
  state.browser.mockClear();
  state.placeBody.mockClear();
  state.placement.mockClear();
});
afterEach(() => setLang("ja"));

it.each(["ja", "en"] as const)("%s: 凡例だけを切り替え、操作の帯は同じ位置と内容を保つ", (lang) => {
  setLang(lang);
  const legend = getT().systems.layout3d.axesLegend;
  const on = render();
  expect(on).toContain(legend);
  expect(on).not.toContain("<h2");
  state.toggle(false);
  const off = render();
  expect(off).not.toContain(legend);
  const toolbar = (html: string) => html.slice(0, html.indexOf('<div class="grid min-w-0'));
  expect(toolbar(off)).toBe(toolbar(on));
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({ axes: null });
});

it("スライダーの変更を場面に渡し、選んだ部品を編集対象として保つ", () => {
  render();
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({ structureOpacity: 0.3 });
  const { onSelect } = state.scene.mock.lastCall![0] as { onSelect: (id: string) => void };
  onSelect(design.parts[0]!.id);
  for (const opacity of [0, 0.5, 1]) {
    state.slide(opacity);
    const html = render();
    expect(state.scene.mock.lastCall?.[0]).toMatchObject({
      structureOpacity: opacity,
      selected: design.parts[0]!.id,
    });
    expect(html).toContain(getT().systems.layout3d.placementOf(design.parts[0]!.id));
  }
});

it("編集できない間（形態の切り替え直後）は、インスペクタの配置の欄も読み取り専用にする", () => {
  state.selected = design.parts[0]!.id;
  renderToStaticMarkup(
    <Layout3D variant="placement" design={design} com={null} configuration="B" editable={false} />,
  );
  expect(state.placement.mock.lastCall?.[0]).toMatchObject({ readOnly: true });
  renderToStaticMarkup(
    <Layout3D variant="placement" design={design} com={null} configuration="B" />,
  );
  expect(state.placement.mock.lastCall?.[0]).toMatchObject({ readOnly: false });
});

type BrowserProps = {
  selected: string | null;
  onSelect: (id: string) => void;
  onHidden: (hidden: Set<string>) => void;
};
type SceneProps = { boxes: { id: string }[]; selected: string | null; focus: unknown };

it("ツリーで隠した部品は場面に渡さず、ツリーで押した部品は選んで視点を寄せる", () => {
  const id = design.parts[0]!.id;
  render();
  const browser = () => state.browser.mock.lastCall![0] as BrowserProps;
  const scene = () => state.scene.mock.lastCall![0] as SceneProps;
  expect(scene().boxes.map((b) => b.id)).toEqual([id]);
  browser().onHidden(new Set([id]));
  render();
  expect(scene().boxes).toEqual([]);
  browser().onHidden(new Set());
  browser().onSelect(id);
  render();
  expect(scene()).toMatchObject({ selected: id, focus: { id, n: 1 } });
  expect(browser().selected).toBe(id);
  browser().onSelect(id);
  render();
  expect(scene().focus).toEqual({ id, n: 2 });
});

it("3D で選んだ部品はツリーでも選ばれ、視点は動かさない", () => {
  const id = design.parts[0]!.id;
  render();
  (state.scene.mock.lastCall![0] as { onSelect: (id: string) => void }).onSelect(id);
  render();
  expect((state.browser.mock.lastCall![0] as BrowserProps).selected).toBe(id);
  expect((state.scene.mock.lastCall![0] as SceneProps).focus).toBeNull();
});

it("座標の表示の切り替えを場面に渡す", () => {
  const L = getT().systems.layout3d;
  const html = render();
  for (const key of ["origin", "grid", "gizmo"] as const) expect(html).toContain(L.helper[key]);
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({
    helpers: { origin: false, grid: false, gizmo: true },
  });
  state.helpers = { origin: false, grid: true, gizmo: false };
  render();
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({ helpers: state.helpers });
});

it.each(["ja", "en"] as const)(
  "%s: ホームポジションのボタンを出し、押した回数を場面に渡す",
  (lang) => {
    setLang(lang);
    const label = getT().systems.layout3d.home;
    expect(render()).toContain(`aria-label="${label}"`);
    expect(state.scene.mock.lastCall?.[0]).toMatchObject({ home: 0 });
    state.home = 2;
    render();
    expect(state.scene.mock.lastCall?.[0]).toMatchObject({ home: 2 });
  },
);

it("視野の表示は、配置では最初から出し、熱の画像では最初は出さない", () => {
  render();
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({ helpers: { fov: true } });
  renderToStaticMarkup(<Layout3D variant="heat" design={design} colorOf={() => "#000000"} />);
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({ helpers: { fov: false } });
});

it("熱の画像: 太陽方向があれば矢印を最初から場面に渡し、切り替えで外せる。配置にはボタンも矢印も無い", () => {
  const L = getT().systems.layout3d;
  const sun = { dir: [0.6, 0, 0.8] as [number, number, number], eclipse: false };
  const heat = (extra: { sun?: typeof sun | null }) =>
    renderToStaticMarkup(
      <Layout3D
        variant="heat"
        design={design}
        colorOf={() => "#000000"}
        corner={<i>CORNER</i>}
        {...extra}
      />,
    );
  const html = heat({ sun });
  expect(html).toContain(L.helper.sun);
  expect(html).toContain("CORNER");
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({ helpers: { sun: true }, sun });
  // 日陰のときの印は値のまま渡る（薄く描くのは場面）
  heat({ sun: { ...sun, eclipse: true } });
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({ sun: { eclipse: true } });
  state.helpers = { fov: false, origin: false, grid: false, gizmo: true, sun: false };
  heat({ sun });
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({ sun: null });
  state.helpers = null;
  // 太陽方向が無ければ（非定常でなければ）ボタンも矢印も出さない
  const none = heat({});
  expect(none).not.toContain(L.helper.sun);
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({ sun: null });
  expect(render()).not.toContain(L.helper.sun);
  expect(state.scene.mock.lastCall?.[0]).toMatchObject({ sun: null, helpers: { sun: false } });
});

it.each([undefined, "STOWED"])("3D の移動は表示中の形態 %s に送る", (configuration) => {
  render(configuration);
  const { edit } = state.scene.mock.lastCall![0] as { edit: SceneEdit };
  const id = design.parts[0]!.id;
  const onFailed = vi.fn();
  edit.onPlace(id, [0.1, 0.2, 0.3], [1, 0, 0, 0], onFailed, vi.fn());
  expect(state.placeBody).toHaveBeenLastCalledWith(
    expect.objectContaining({
      part: id,
      configuration,
      position: { x: 0.1, y: 0.2, z: 0.3, unit: "m" },
      orientation: { w: 1, x: 0, y: 0, z: 0 },
    }),
  );
  expect(onFailed).not.toHaveBeenCalled();
});

it("取付の根も 3D で動かせる: 離したときの機体座標がそのまま配置の依頼になる", () => {
  const s = Math.SQRT1_2;
  const root = {
    ...design.parts[0]!,
    id: "FRAME",
    mount: null,
    body: bodyAt([-0.045, 0, 0], [1, 0, 0, 0], true),
  };
  renderToStaticMarkup(
    <Layout3D variant="placement" design={{ ...design, parts: [root] }} com={null} />,
  );
  const props = state.scene.mock.lastCall![0] as {
    boxes: { id: string; position: number[] }[];
    edit?: SceneEdit;
  };
  // 根は掴む対象から外れない（箱は根の位置に出て、編集の手段が渡る）
  expect(props.boxes).toMatchObject([{ id: "FRAME", position: [-0.045, 0, 0] }]);
  expect(props.edit).toBeDefined();
  props.edit!.onPlace("FRAME", [0.01, 0.02, 0.03], [s, 0, 0, s], vi.fn(), vi.fn());
  expect(state.placeBody).toHaveBeenCalledWith(
    expect.objectContaining({
      part: "FRAME",
      position: { x: 0.01, y: 0.02, z: 0.03, unit: "m" },
      orientation: { w: s, x: 0, y: 0, z: s },
    }),
  );
});

it("保存の失敗は、その要求ごとに復元する（続けて別の部品を保存しても、前の要求の失敗が取りこぼされない）", async () => {
  render();
  const { edit } = state.scene.mock.lastCall![0] as { edit: SceneEdit };
  const id = design.parts[0]!.id;
  const first = vi.fn();
  const second = vi.fn();
  const firstSaved = vi.fn();
  const secondSaved = vi.fn();
  state.placeBody.mockRejectedValueOnce(new Error("x"));
  state.placeBody.mockResolvedValueOnce(undefined);
  edit.onPlace(id, [0.1, 0, 0], [1, 0, 0, 0], first, firstSaved);
  edit.onPlace(id, [0.2, 0, 0], [1, 0, 0, 0], second, secondSaved);
  await Promise.resolve();
  await Promise.resolve();
  expect(first).toHaveBeenCalledTimes(1);
  expect(second).not.toHaveBeenCalled();
  expect(firstSaved).not.toHaveBeenCalled();
  expect(secondSaved).toHaveBeenCalledTimes(1);
});
