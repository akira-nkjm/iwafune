import { describe, expect, it } from "vitest";
import type { OrbitViewPath } from "@/api/types";
import { helioMissionFixture as mission, heliocentricFixture as view } from "@/test/orbit-view";
import {
  bodiesByRole,
  eclipticPath,
  helioCentral,
  helioMarks,
  helioPlanets,
  planetAt,
  planetAtPhase,
  planetsNow,
  reach,
  SCENE_EXTENT,
  sceneScale,
  shownEclipticPaths,
  spacecraftAt,
} from "./heliocentric-model";
import { missionTime } from "./view-model";

const AU = 1.5e11;
const frame = view.frames[0];
if (!frame) throw new Error("fixture");

describe("日心の見方の選び", () => {
  it("フレームの天体は API の役割で分ける: 中心は太陽、惑星は other", () => {
    expect(helioCentral(view, frame)?.body).toBe("sun");
    expect(bodiesByRole(view, frame, "other").map((b) => b.body)).toEqual(["earth", "mars"]);
    expect(helioPlanets(view, frame).map((p) => p.body)).toEqual(["earth", "mars"]);
  });

  it("黄道の座標が無い惑星・時刻と長さが合わない惑星は出さない", () => {
    const bodies = view.bodies.map((b) => ({
      ...b,
      bodies: b.bodies.map((x) =>
        x.body === "earth" && x.path ? { ...x, path: { ...x.path, ecliptic_m: null } } : x,
      ),
    }));
    expect(helioPlanets({ ...view, bodies }, frame).map((p) => p.body)).toEqual(["mars"]);
  });
});

describe("区間の軌道（黄道の座標）", () => {
  it("区間の位置の列を黄道の座標に置き換える（時刻は区間のまま）。黄道の座標が無い区間は null", () => {
    const path = eclipticPath(view, 0);
    expect(path?.t_s).toEqual(view.phases[0]?.path?.t_s);
    expect(path?.position_m[0]).toEqual(view.phases[0]?.path?.ecliptic_m?.[0]);
    // 地球まわりの区間（黄道の座標なし）
    expect(eclipticPath(mission, 0)).toBeNull();
    expect(shownEclipticPaths(mission, [0, 1]).map((p) => p.index)).toEqual([1]);
    expect(shownEclipticPaths(mission, [])).toEqual([]);
  });

  it("宇宙機の位置は区間の時刻の補間: 始めは 1 AU、真ん中は動径 1.26 AU、終わりは 1.52 AU", () => {
    const at = (t: number) => spacecraftAt(view, 0, t);
    expect(at(0)?.[0]).toBeCloseTo(AU, 0);
    const mid = at(500_000);
    expect(Math.hypot(mid?.[0] ?? 0, mid?.[1] ?? 0)).toBeCloseTo(1.26 * AU, -3);
    // 補間は弦の上: 真ん中の点は 5 点の列の 3 つ目に等しい
    expect(mid).toEqual(view.phases[0]?.path?.ecliptic_m?.[2]);
    expect(Math.hypot(...(at(1_000_000) ?? [0]))).toBeCloseTo(1.52 * AU, -3);
    // 範囲の外は端に寄せる
    expect(at(2_000_000)).toEqual(at(1_000_000));
  });
});

describe("惑星の位置（ミッションの時計 ← 区間の時刻）", () => {
  const earth = helioPlanets(view, frame)[0];
  if (!earth) throw new Error("fixture");

  it("区間の時刻に区間の始め（start_s）を足して、惑星の列を引く", () => {
    expect(missionTime(view.phases[0], 0)).toBe(100_000);
    // 列は 100000 s から 2e6 s ごとに 90°: 区間の始めは角度 0、1e6 s 後は 45°（隣の点の間の線形補間）
    const start = planetAtPhase(view, earth, 0, 0);
    expect(start?.[0]).toBeCloseTo(AU, 0);
    expect(start?.[1]).toBeCloseTo(0, 0);
    const half = planetAtPhase(view, earth, 0, 1_000_000);
    // 弦の真ん中: (1 AU, 1 AU) / 2
    expect(half?.[0]).toBeCloseTo(AU / 2, 0);
    expect(half?.[1]).toBeCloseTo(AU / 2, 0);
    expect(planetAt(earth, 100_000)).toEqual(start);
  });

  it("惑星の位置は区間が無ければ null（輪はそのまま）", () => {
    const now = planetsNow(view, [earth], null, 0);
    expect(now[0]?.at).toBeNull();
    expect(now[0]?.planet.ring).toHaveLength(5);
    expect(planetsNow(view, [earth], 0, 0)[0]?.at).not.toBeNull();
  });
});

describe("印と図の広がり", () => {
  it("描く区間の印だけを、黄道の座標で（出発と到着）", () => {
    const marks = helioMarks(view, frame, [0]);
    expect(marks.map((m) => m.kind)).toEqual(["maneuver", "arrival"]);
    expect(marks.map((m) => m.body.label_en)).toEqual(["Earth", "Mars"]);
    expect(marks[0]?.position).toEqual(view.events[0]?.ecliptic_m);
    // 描く区間から外せば出ない
    expect(helioMarks(view, frame, [])).toEqual([]);
    // 黄道の座標の無い印は出ない
    const noEcliptic = { ...view, events: view.events.map((e) => ({ ...e, ecliptic_m: null })) };
    expect(helioMarks(noEcliptic, frame, [0])).toEqual([]);
  });

  it("原点からの距離の最大", () => {
    expect(reach([])).toBe(0);
    expect(
      reach([
        [3, 4, 0],
        [0, 0, 1],
      ]),
    ).toBe(5);
  });

  it("3D の拡大率は、選んだ区間に合わせるとき、ほかの区間を描いても変わらない（惑星の軌道はいつも収める）", () => {
    const at = (index: number, r: number) => ({
      index,
      path: { t_s: [0], position_m: [[r, 0, 0]] } as unknown as OrbitViewPath,
    });
    const [near, far] = [at(0, 2), at(1, 100)];
    expect(sceneScale([near, far], [], 0, "current")).toBe(SCENE_EXTENT / 2);
    expect(sceneScale([near, far], [], 0, "current")).toBe(sceneScale([near], [], 0, "current"));
    expect(sceneScale([near, far], [[[0, 4, 0]]], 0, "current")).toBe(SCENE_EXTENT / 4);
    expect(sceneScale([near, far], [], 0, "all")).toBe(SCENE_EXTENT / 100);
    expect(sceneScale([], [], null, "current")).toBe(1);
  });
});
