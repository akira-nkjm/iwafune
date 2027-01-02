import { describe, expect, it } from "vitest";
import {
  earthFrame,
  earthPhase,
  heliocentricFixture,
  helioMissionFixture,
  lunarFixture,
  orbitViewFixture as view,
} from "@/test/orbit-view";
import { toPlane } from "./rotating-model";
import {
  bracket,
  carryShown,
  currentPhase,
  eclipseAt,
  eclipseLines3d,
  eclipseLinesTrack,
  frameOfPhase,
  isHeliocentric,
  isViewable,
  missionTime,
  orbitLayers,
  otherShadows,
  phaseGroups,
  phaseTone,
  reconcilePhases,
  scale3,
  sceneExtent,
  shadowsAt,
  sliceByTime,
  subSatellitePoint,
  sunDirection,
  togglePhase,
  unit,
  unviewableReason,
  vecAt,
  viewableIndices,
  viewerFrames,
} from "./view-model";

const path = view.phases[0]?.path;
const track = view.phases[0]?.ground_track;

describe("サンプルの補間", () => {
  it("時刻を挟む 2 点と比を返し、範囲の外は端に寄せる", () => {
    const ts = [0, 10, 30];
    expect(bracket(ts, 5)).toEqual({ i: 0, f: 0.5 });
    expect(bracket(ts, 20)).toEqual({ i: 1, f: 0.5 });
    expect(bracket(ts, -3)).toEqual({ i: 0, f: 0 });
    expect(bracket(ts, 99)).toEqual({ i: 1, f: 1 });
  });

  it("位置はサンプルの間を線形に補間する（サンプルの時刻ちょうどはその点）", () => {
    if (!path) throw new Error("fixture");
    expect(vecAt(path.t_s, path.position_m, 0)).toEqual([7_000_000, 0, 0]);
    expect(vecAt(path.t_s, path.position_m, 500)).toEqual([3_500_000, 3_500_000, 0]);
    expect(vecAt(path.t_s, path.position_m, 2000)).toEqual([-7_000_000, 0, 0]);
    expect(vecAt([], [], 1)).toBeNull();
  });
});

describe("蝕の区間の線", () => {
  it("3D の軌道の上の線は、両端を補間した点と、区間の中のサンプルでできる", () => {
    if (!path) throw new Error("fixture");
    const lines = eclipseLines3d(path, view.eclipses, 0, "earth");
    expect(lines.map((l) => l.kind)).toEqual(["penumbra", "umbra"]);
    const umbra = lines[1]?.points ?? [];
    // 1500〜2500 s: 始めと終わりの補間点の間に、2000 s のサンプルが 1 つ
    expect(umbra).toHaveLength(3);
    expect(umbra[0]).toEqual([-3_500_000, 3_500_000, 0]);
    expect(umbra[1]).toEqual([-7_000_000, 0, 0]);
    expect(umbra[2]).toEqual([-3_500_000, -3_500_000, 0]);
    // ほかの区間の蝕は含まない
    expect(eclipseLines3d(path, view.eclipses, 1, "earth")).toEqual([]);
  });

  it("サンプルの無い所（幅 0 の区間）は線にしない", () => {
    expect(
      sliceByTime([0, 1], [[0], [1]], 0.5, 0.5, (ts, pts, t) => pts[bracket(ts, t).i] ?? null),
    ).toEqual([]);
  });

  it("地上軌跡の上の線は、日付変更線で分かれた線分ごとに時刻で切り出す", () => {
    if (!track) throw new Error("fixture");
    // 半影 1200〜1500 s は最初の線分の中（1000〜1500 s。1200 s は 1000→1500 s の 2/5 で [162, 24]）。本影 1500〜2500 s は 2 つめの線分（1500〜4000 s）の中
    const lines = eclipseLinesTrack(track, view.eclipses, 0, "earth");
    // 線分の端で重なるだけの区間（長さ 0）は線にしない: 半影と本影の 2 本だけ
    expect(lines).toHaveLength(2);
    const penumbra = lines.find((l) => l.kind === "penumbra");
    const umbra = lines.find((l) => l.kind === "umbra");
    expect(penumbra?.points[0]).toEqual([162, 24]);
    expect(penumbra?.points.at(-1)).toEqual([180, 30]);
    expect(umbra?.points[0]).toEqual([-180, 30]);
    // 2000 s のサンプルを通り、2500 s は −150° と −100° の間（2000→4000 s の 1/4）で補間
    expect(umbra?.points[1]).toEqual([-150, 10]);
    expect(umbra?.points.at(-1)).toEqual([-137.5, 2.5]);
  });

  it("時刻が蝕の中か（本影が半影より優先）", () => {
    expect(eclipseAt(view.eclipses, 0, 100)).toBeNull();
    expect(eclipseAt(view.eclipses, 0, 1300)).toBe("penumbra");
    expect(eclipseAt(view.eclipses, 0, 1500)).toBe("umbra");
    expect(eclipseAt(view.eclipses, 0, 2600)).toBeNull();
    expect(eclipseAt(view.eclipses, 1, 1700)).toBeNull();
  });
});

describe("影を作る天体", () => {
  it("入っている影を天体ごとに 1 つずつ、中心天体を先に挙げる", () => {
    // 地球の半影 0〜3500 s・本影 1000〜3000 s の中に、月の半影 1200〜1500 s・本影 1500〜2500 s
    expect(shadowsAt(lunarFixture, 0, 500)).toEqual([{ caster: "earth", kind: "penumbra" }]);
    expect(shadowsAt(lunarFixture, 0, 2000)).toEqual([
      { caster: "moon", kind: "umbra" },
      { caster: "earth", kind: "umbra" },
    ]);
    expect(shadowsAt(lunarFixture, 0, 3800)).toEqual([]);
    expect(shadowsAt(view, 0, 2000)).toEqual([{ caster: "earth", kind: "umbra" }]);
  });

  it("中心天体のほかの影は、現れる段だけ。中心天体の影しか無ければ空", () => {
    expect(otherShadows(lunarFixture, "moon")).toEqual([
      { caster: "earth", kind: "umbra" },
      { caster: "earth", kind: "penumbra" },
    ]);
    expect(otherShadows(view, "earth")).toEqual([]);
  });

  it("軌道の上の線は、中心天体の影とほかの天体の影を区別する", () => {
    const lunarPath = lunarFixture.phases[0]?.path;
    if (!lunarPath) throw new Error("fixture");
    const lines = eclipseLines3d(lunarPath, lunarFixture.eclipses, 0, "moon");
    expect(lines.map((l) => [l.kind, l.other])).toEqual([
      ["penumbra", true],
      ["umbra", true],
      ["penumbra", false],
      ["umbra", false],
    ]);
  });
});

describe("軌道の層", () => {
  it("選んだ区間の順と色を保ち、対応する蝕だけを平面へ写す", () => {
    if (!path) throw new Error("fixture");
    const layers = orbitLayers(
      [
        { index: 4, path, central: "earth" },
        { index: 0, path, central: "earth" },
      ],
      view.eclipses,
      toPlane,
      0,
    );
    expect(layers.map(({ index, tone, muted }) => ({ index, tone, muted }))).toEqual([
      { index: 4, tone: phaseTone(4), muted: true },
      { index: 0, tone: phaseTone(0), muted: false },
    ]);
    // 時刻を動かす区間は、ほかの線に隠れないよう最後に置く
    const other = orbitLayers(
      [
        { index: 0, path, central: "earth" },
        { index: 4, path, central: "earth" },
      ],
      [],
      toPlane,
      0,
    );
    expect(other.map((l) => l.index)).toEqual([4, 0]);
    expect(layers[0]?.eclipses).toEqual([]);
    expect(layers[1]?.eclipses.map(({ kind }) => kind)).toEqual(["penumbra", "umbra"]);
    expect(layers[1]?.eclipses[1]?.points).toEqual([
      [-3_500_000, 3_500_000],
      [-7_000_000, 0],
      [-3_500_000, -3_500_000],
    ]);
  });

  it("軌道の点と補間した蝕の両端を同じ縮尺で 3D に写す", () => {
    if (!path) throw new Error("fixture");
    const [layer] = orbitLayers(
      [{ index: 0, path, central: "earth" }],
      view.eclipses,
      (points) => scale3(points, 0.5),
      0,
    );
    expect(layer?.points).toEqual([
      [3_500_000, 0, 0],
      [0, 3_500_000, 0],
      [-3_500_000, 0, 0],
      [0, -3_500_000, 0],
      [3_500_000, 0, 0],
    ]);
    expect(layer?.eclipses[1]?.points).toEqual([
      [-1_750_000, 1_750_000, 0],
      [-3_500_000, 0, 0],
      [-1_750_000, -1_750_000, 0],
    ]);
  });
});

describe("直下点", () => {
  it("線分の中の時刻は補間し、日付変更線の境の点は両側の線分で同じ時刻", () => {
    if (!track) throw new Error("fixture");
    expect(subSatellitePoint(track, 500)).toEqual([125, 10]);
    expect(subSatellitePoint(track, 1250)).toEqual([165, 25]);
    expect(subSatellitePoint(track, 3000)).toEqual([-125, -5]);
    expect(subSatellitePoint(track, 4000)).toEqual([-100, -20]);
  });

  it("範囲の外の時刻は、いちばん近い端に寄せる", () => {
    if (!track) throw new Error("fixture");
    expect(subSatellitePoint(track, -50)).toEqual([100, 0]);
    expect(subSatellitePoint(track, 9000)).toEqual([-100, -20]);
    expect(subSatellitePoint({ segments: [], t_s: [] }, 1)).toBeNull();
  });
});

describe("太陽の向きと時計", () => {
  it("太陽の位置の列を補間して単位ベクトルにする（ミッションの時計）", () => {
    const bodies = view.bodies[0];
    expect(sunDirection(bodies, 0)).toEqual([1, 0, 0]);
    const mid = sunDirection(bodies, 5000);
    expect(mid?.[0]).toBeCloseTo(Math.SQRT1_2, 12);
    expect(mid?.[1]).toBeCloseTo(Math.SQRT1_2, 12);
    expect(sunDirection({ central: "earth", bodies: [] }, 0)).toBeNull();
    expect(unit([0, 0, 0])).toBeNull();
  });

  it("区間の時刻に区間の始めを足してミッションの時計にする", () => {
    expect(missionTime({ ...earthPhase, start_s: 100 }, 5)).toBe(105);
    expect(missionTime(undefined, 5)).toBe(5);
  });
});

describe("区間の切り替えと選び", () => {
  it("描ける区間だけが入り、入れる・外すは昇順を保つ", () => {
    const viewable = [0, 3];
    expect(togglePhase([], 3, viewable)).toEqual([3]);
    expect(togglePhase([3], 0, viewable)).toEqual([0, 3]);
    expect(togglePhase([0, 3], 0, viewable)).toEqual([3]);
    // 描けない区間（添字 1）は入らない
    expect(togglePhase([0], 1, viewable)).toEqual([0]);
  });

  it("時刻を動かす区間: 選んだ区間が描いていればそれ、外れていれば描いている最初の区間", () => {
    expect(currentPhase([0, 2], 2)).toBe(2);
    expect(currentPhase([0, 2], 1)).toBe(0);
    expect(currentPhase([0, 2], null)).toBe(0);
    expect(currentPhase([], 0)).toBeNull();
  });

  it("描ける区間・理由・フレーム", () => {
    const [ok, missing, failed] = view.phases;
    if (!ok || !missing || !failed) throw new Error("fixture");
    expect([isViewable(ok), isViewable(missing), isViewable(failed)]).toEqual([true, false, false]);
    expect([unviewableReason(ok), unviewableReason(missing), unviewableReason(failed)]).toEqual([
      null,
      "missing",
      "error",
    ]);
    // 軌跡が作れていれば、不足入力が残っていても描く（診断は別に出す）
    const withMissing = { ...ok, missing: missing.missing };
    expect(isViewable(withMissing)).toBe(true);
    expect(unviewableReason(withMissing)).toBeNull();
    const frame = view.frames[0];
    if (!frame) throw new Error("fixture");
    expect(viewableIndices(view, frame)).toEqual([0]);
    expect(viewerFrames(view)).toHaveLength(1);
    // 日心のフレーム（見方に黄道面を持つ）も見られる（日心の見方で）
    expect(viewerFrames(heliocentricFixture).map((f) => f.central)).toEqual(["sun"]);
    expect(viewerFrames(heliocentricFixture).every(isHeliocentric)).toBe(true);
    expect(viewerFrames(view).some(isHeliocentric)).toBe(false);
    expect(viewerFrames(helioMissionFixture).map((f) => f.central)).toEqual(["earth", "sun"]);
  });

  it("区間の色は添字から決まり、足りなければ繰り返す", () => {
    expect(phaseTone(0)).toBe("blue");
    expect(phaseTone(10)).toBe(phaseTone(0));
    expect(phaseTone(-1)).toBe(phaseTone(9));
  });
});

describe("図の大きさ", () => {
  it("軌道の広がりは、中心天体の半径に対する中心からの距離の最大", () => {
    expect(sceneExtent(view, [0], 7_000_000)).toBeCloseTo(1, 12);
    expect(sceneExtent(view, [0], 3_500_000)).toBeCloseTo(2, 12);
    expect(sceneExtent(view, [], 3_500_000)).toBeCloseTo(1, 12);
    expect(scale3([[2, 4, 6]], 0.5)).toEqual([[1, 2, 3]]);
  });
});

describe("再取得での描く区間の照らし合わせ", () => {
  const ph = (id: string) => ({ ...earthPhase, id });
  it("添字がずれても区間の ID で追う。なくなった区間は外し、新しい区間は描く", () => {
    const prev = [ph("A"), ph("B"), ph("C")];
    const next = [ph("B"), ph("C"), ph("D")];
    // A と C を描き、C の時刻を動かしていた。A はなくなり、D が増えた
    expect(reconcilePhases(prev, next, [0, 2], 2, [0, 1, 2])).toEqual({
      enabled: [1, 2],
      selected: 1,
    });
  });
  it("明示の選択がなくても、時刻を動かしていた区間（先頭）を ID で引き継ぐ", () => {
    // 先頭は A だった。並びが [B, A] に変わっても、時刻の対象は A のまま
    expect(reconcilePhases([ph("A"), ph("B")], [ph("B"), ph("A")], [0, 1], null, [0, 1])).toEqual({
      enabled: [0, 1],
      selected: 1,
    });
    // 並びが変わらなければ、明示の選択のないまま
    expect(reconcilePhases([ph("A"), ph("B")], [ph("A"), ph("B")], [0, 1], null, [0, 1])).toEqual({
      enabled: [0, 1],
      selected: null,
    });
  });
  it("描けなくなった区間は外し、区間が減って添字が範囲外にならない", () => {
    const prev = [ph("A"), ph("B"), ph("C")];
    const next = [ph("A")];
    expect(reconcilePhases(prev, next, [0, 1, 2], 2, [0])).toEqual({
      enabled: [0],
      selected: null,
    });
  });
});

describe("中心天体ごとの一覧と、見るフレーム", () => {
  const first = view.phases[0] ?? earthPhase;
  const earth = { ...earthFrame, phases: [0] };
  const sun = { ...earthFrame, central: "sun" as const, phases: [3] };
  const v = {
    ...view,
    phases: [
      first,
      // 失敗した区間はどのフレームの `phases` にも入らない
      { ...earthPhase, id: "X", path: null },
      { ...earthPhase, id: "Y", path: null, central: "mars" as const },
      { ...first, id: "Z", central: "sun" as const },
    ],
    frames: [earth, sun],
  };

  it("失敗した区間も中心天体が同じまとまりに入れ、合うフレームが無いものは最後にまとめる", () => {
    expect(phaseGroups(v, v.frames)).toEqual([
      { frame: earth, indices: [0, 1] },
      { frame: sun, indices: [3] },
      { frame: null, indices: [2] },
    ]);
    expect(phaseGroups(v, [])).toEqual([{ frame: null, indices: [0, 1, 2, 3] }]);
  });

  it("選んだ区間のフレームを見る。選んでいなければ、描ける区間のある最初のフレーム", () => {
    expect(frameOfPhase(v, v.frames, 3)).toBe(sun);
    expect(frameOfPhase(v, v.frames, null)).toBe(earth);
    expect(frameOfPhase(v, [{ ...earth, phases: [] }, sun], null)).toBe(sun);
  });
});

describe("再取得での見方の引き継ぎ", () => {
  const first = view.phases[0] ?? earthPhase;
  /** 地球の区間（`E…`）と太陽の区間（`S…`）を ID の並びの順に持つ取得結果 */
  const fetched = (...ids: string[]) => {
    const central = (id: string) => (id.startsWith("S") ? ("sun" as const) : ("earth" as const));
    const frames = (["earth", "sun"] as const).flatMap((c) => {
      const phases = ids.flatMap((id, i) => (central(id) === c ? [i] : []));
      return phases.length > 0 ? [{ ...earthFrame, central: c, phases }] : [];
    });
    const phases = ids.map((id) => ({ ...first, id, central: central(id) }));
    return { view: { ...view, phases, frames }, frames };
  };

  it("見ている中心天体の区間をすべて外していても、選んだ区間とその中心天体を保つ", () => {
    // 太陽の区間を選んだまま外し、地球の区間だけが描く側にある
    expect(carryShown(fetched("E1", "S1"), fetched("E0", "E1", "S1"), [0], 1)).toEqual({
      enabled: [0, 1],
      selected: 2,
      changed: false,
    });
  });

  it("選んだ区間がなくなっても、同じ中心天体の区間があれば中心天体を保ち、時刻は初めに戻す", () => {
    const prev = fetched("E1", "S1", "S2");
    // 描いている区間を先に選ぶ。無ければ、描いていない区間でも選ぶ
    expect(carryShown(prev, fetched("E1", "S2"), [0, 1, 2], 1)).toEqual({
      enabled: [0, 1],
      selected: 1,
      changed: true,
    });
    expect(carryShown(prev, fetched("E1", "S2"), [0], 1)).toEqual({
      enabled: [0],
      selected: 1,
      changed: false,
    });
  });

  it("見ている中心天体の区間がすべてなくなったら、別の中心天体に替わり、時刻は初めに戻す", () => {
    expect(carryShown(fetched("E1", "S1"), fetched("S1"), [0, 1], 0)).toEqual({
      enabled: [0],
      selected: null,
      changed: true,
    });
  });

  it("時刻を動かす区間が同じなら、並びが変わっても時刻はそのまま", () => {
    expect(carryShown(fetched("E1", "E2"), fetched("E2", "E1"), [0, 1], null)).toEqual({
      enabled: [0, 1],
      selected: 1,
      changed: false,
    });
  });
});
