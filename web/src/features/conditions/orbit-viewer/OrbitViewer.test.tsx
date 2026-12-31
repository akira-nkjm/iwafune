import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router";
import { describe, expect, it, vi } from "vitest";
import type { OrbitView } from "@/api/types";
import { getT } from "@/i18n";
import {
  earthFrame,
  heliocentricFixture,
  helioMissionFixture,
  lunarFixture,
  orbitViewFixture,
  rotatingFixture,
} from "@/test/orbit-view";
import type { ViewerInitial } from "./FrameViewer";
import { ViewerBody } from "./OrbitViewer";
import type { SurfaceOverlay } from "./overlay-model";
import { PhaseList } from "./PhaseList";

// three.js の場面（WebGL）は node では描かない。渡された層と太陽・衛星の有無だけを印にする
vi.mock("./LazySpaceView", () => ({
  LazySpaceView: (p: {
    layers: unknown[];
    sun: unknown;
    satellite: unknown;
    extent: number;
    rings?: unknown[];
    marks?: { name: string }[];
    bodies?: { name: string }[];
    farBodies?: { name: string }[];
    sight?: { blocked: boolean } | null;
    central?: { radius: number; tone?: string; name?: string };
    graticule?: boolean;
    surface?: SurfaceOverlay;
    coastline?: unknown[];
  }) => (
    <div
      data-testid="scene-stub"
      data-layers={p.layers.length}
      data-rings={p.rings?.length ?? 0}
      data-marks={p.marks?.length ?? 0}
      data-bodies={p.bodies?.length ?? 0}
      data-central={p.central ? "yes" : "no"}
      data-names={[p.central, ...(p.bodies ?? []), ...(p.farBodies ?? []), ...(p.marks ?? [])]
        .map((x) => x?.name ?? "")
        .join("|")}
      data-sight={p.sight ? (p.sight.blocked ? "blocked" : "clear") : "none"}
      data-graticule={p.graticule === false ? "no" : "yes"}
      data-sun={p.sun ? "yes" : "no"}
      data-satellite={p.satellite ? "yes" : "no"}
      data-spin={p.surface?.rotation}
      data-coast={p.coastline?.length ?? 0}
      data-stations={p.surface?.stations.length}
      data-links={p.surface?.stations.filter((s) => s.visible).length}
      data-footprints={p.surface?.footprints.length}
    />
  ),
}));

function render(view = orbitViewFixture, initial?: ViewerInitial): string {
  return renderToStaticMarkup(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <ViewerBody view={view} design={undefined} initial={initial} />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe("軌道ビューアのタブ", () => {
  const m = getT().conditions.viewer;
  const fixed = m.rotating.fixed("太陽", "地球");

  it("フェーズの一覧: 描ける区間は名前・種類・API の整形済みの周期・高度・期間とスイッチ、描けない区間は理由", () => {
    const html = render();
    expect(html).toContain(`aria-label="${m.phases}"`);
    // 描ける区間
    expect(html).toContain("Early orbit");
    expect(html).toContain(m.kind.orbit);
    // 高度の範囲は、最小と最大の間でだけ折り返せるように 2 つに分けて出す
    for (const text of ["67 min", "620 km –", "630 km"]) expect(html).toContain(`>${text}</span>`);
    expect(html).toContain(`aria-label="${m.phaseShow("Early orbit")}"`);
    expect(html).toContain(`aria-label="${m.phasePick("Early orbit")}"`);
    expect(html).toContain('role="switch"');
    // 描けない区間: スイッチは出さず、理由（不足入力の表示・サンプルの失敗）を出す
    expect(html).toContain("Cruise");
    expect(html).toContain(m.noOrbit);
    expect(html).toContain("conditions.orbit.altitude");
    expect(html).toContain("Decay");
    expect(html).toContain(m.noSamples);
    expect(html).toContain("The propagation failed.");
    expect(html).not.toContain(`aria-label="${m.phaseShow("Cruise")}"`);
    expect(html).not.toContain(`aria-label="${m.phaseShow("Decay")}"`);
  });

  it("3D が初めの表示: 2D と 3D の切り替え・場面・太陽と衛星を渡す", () => {
    const html = render();
    expect(html).toContain(`aria-label="${m.views}"`);
    expect(html).toContain(`>${m.view3d}</button>`);
    expect(html).toContain(`>${m.viewTrack}</button>`);
    expect(html).toContain('data-testid="orbit-3d"');
    expect(html).toContain('data-layers="1"');
    expect(html).toContain('data-sun="yes"');
    expect(html).toContain('data-satellite="yes"');
    expect(html).toContain(m.caption3d);
    expect(html).not.toContain(m.captionTrack);
    expect(html).not.toContain('data-testid="ground-track-map"');
  });

  it("地上軌跡に切り替えると、格子線の地図・地上局・直下点・海岸線を描かない旨の注記", () => {
    const html = render(orbitViewFixture, { mode: "ground_track", time: 500 });
    expect(html).toContain('data-testid="ground-track-map"');
    expect(html).toContain(`aria-label="${m.map}"`);
    expect(html).toContain("Ground One");
    expect(html).toContain('data-testid="sub-satellite-point"');
    expect(html).toContain(m.captionTrack);
    // 海岸線は 1 つの path にまとめる（折れ線 2 本）
    expect(html).toMatch(/data-testid="coastline" d="M[^M"]+M[^M"]+"/);
    expect(html).toContain(m.lon);
    // 格子線の目盛りの文字は辞書（符号と度の記号）から出す
    expect(html).toContain(m.tick(-150));
    expect(html).toContain(m.tick(30));
    expect(html).toContain(m.lat);
    expect(html).not.toContain('data-testid="orbit-3d"');
    // 直下点は 500 s の補間: 経度 125°、緯度 10° → 図の座標 (44 + 305 × 2, 10 + 80 × 2)
    expect(html).toContain('cx="654"');
    expect(html).toContain('cy="170"');
  });

  it("時刻のスライダーと再生・速さ、読み出し（フェーズ・経過・始めの日・蝕）", () => {
    const html = render(orbitViewFixture, { time: 1600 });
    expect(html).toContain(`aria-label="${m.time.slider}"`);
    expect(html).toContain('type="range"');
    expect(html).toContain('max="4000"');
    expect(html).toContain('value="1600"');
    expect(html).toContain(m.time.play);
    expect(html).toContain(`aria-label="${m.time.speed}"`);
    expect(html).toContain('data-testid="viewer-readout"');
    expect(html).toContain("2031-05-02T00:00:00Z");
    // 1600 s は本影の中
    expect(html).toContain(m.eclipse.umbra);
    // 周期的な軌道の注記
    expect(html).toContain(m.repeats);
  });

  it("影を作る天体が 2 つあれば、読み出しと凡例に天体の名前を書き、帯の色を分ける", () => {
    const { shadowOf } = getT().modes;
    const row = (html: string) => /data-testid="viewer-eclipse">([^<]*)</.exec(html)?.[1];
    // 表示名の表が届く前は、天体の綴りを名前にする
    const both = render(lunarFixture, { time: 2000 });
    expect(row(both)).toBe(
      `${shadowOf("moon", m.eclipse.umbra)}, ${shadowOf("earth", m.eclipse.umbra)}`,
    );
    expect(both.split('data-testid="time-band-other-shadow"')).toHaveLength(3);
    for (const body of ["moon", "earth"]) {
      expect(both).toContain(`${shadowOf(body, m.eclipse.penumbra)}</li>`);
    }
    expect(row(render(lunarFixture, { time: 3800 }))).toBe(m.readout.sunlit);
    // 中心天体の影だけなら名前を書かず、帯も 1 色
    const one = render(orbitViewFixture, { time: 2000 });
    expect(row(one)).toBe(m.eclipse.umbra);
    expect(one).not.toContain('data-testid="time-band-other-shadow"');
  });

  it("地上局の可視は地図と読み出しと 3D に反映し、可視範囲は切り替えで描く", () => {
    const map = render(orbitViewFixture, { mode: "ground_track", time: 1600 });
    expect(map).toContain('data-testid="station-visibility"');
    expect(map).not.toContain('data-testid="visibility-footprint"');
    expect(map).toContain('data-testid="viewer-visible-stations">Ground One</dd>');
    expect(map).toContain('data-testid="viewer-date" dateTime="2031-05-02T00:33:20Z"');
    const footprint = render(orbitViewFixture, {
      mode: "ground_track",
      time: 1600,
      shown: { footprint: true },
    });
    expect(footprint).toContain('data-testid="visibility-footprint" d="M-600 40l1 2"');

    const space = render(orbitViewFixture, { time: 1500, shown: { footprint: true } });
    expect(space).toContain('data-spin="6.35"');
    expect(space).toContain('data-coast="6"');
    expect(space).toContain('data-stations="1"');
    expect(space).toContain('data-links="1"');
    expect(space).toContain('data-footprints="1"');
    expect(render(orbitViewFixture, { time: 1000 })).toContain('data-links="0"');
  });

  it("日心の読み出しは軌道の始めでそのサンプルの太陽と地球の距離を表示する", () => {
    const html = render(heliocentricFixture, { time: 0 });
    expect(html).toContain('data-testid="viewer-sun-distance">1 AU</dd>');
    expect(html).toContain('data-testid="viewer-earth-distance">1 Mm</dd>');
    expect(html).toContain('data-testid="viewer-light-time">3.34 ms</dd>');
  });

  it("描くフェーズをすべて外すと、案内を出し、時刻は動かせない", () => {
    const html = render(orbitViewFixture, { enabled: [] });
    expect(html).toContain(m.nothingShown);
    expect(html).toContain(m.time.none);
    expect(html).not.toContain('data-testid="orbit-3d"');
    expect(html).toContain("disabled");
  });

  it("描けるフェーズが無いときは、理由（不足入力と、サンプルの失敗）を出す", () => {
    const phases = orbitViewFixture.phases.slice(1);
    const html = render({
      ...orbitViewFixture,
      frames: [{ ...earthFrame, phases: [0, 1] }],
      phases,
    });
    expect(html).toContain(m.empty);
    expect(html).toContain(m.noOrbit);
    expect(html).toContain("conditions.orbit.altitude");
    expect(html).toContain("The propagation failed.");
    expect(html).not.toContain('role="switch"');
  });

  it("日心のフレームだけでも描ける: 座標系は太陽中心だけで、黄道面の図が初めの表示", () => {
    const html = render(heliocentricFixture);
    expect(html).toContain('data-testid="helio-plane"');
    expect(html).not.toContain('data-testid="orbit-3d"');
    expect(html).toContain(`>${m.helio.view}</button>`);
    expect(html).not.toContain(`>${m.inertial.view}</button>`);
    expect(html).not.toContain(`>${m.viewTrack}</button>`);
    // 描き方（平面と 3D）の切り替え
    expect(html).toContain(`aria-label="${m.dims}"`);
    expect(html).toContain(m.helio.caption);
  });

  it("日心の平面: 太陽・惑星の名前と輪・遷移の軌跡・出発と到着の印・宇宙機・黄道の軸", () => {
    const html = render(heliocentricFixture, { time: 500_000 });
    expect(html).toContain(`aria-label="${m.helio.plane}"`);
    expect(html).toContain(m.helio.axisX);
    expect(html).toContain(">太陽</text>");
    expect(html).toContain(">地球</text>");
    expect(html).toContain(">火星</text>");
    // 惑星の記号は 2 つ、輪も 2 つ。遷移の軌跡は 1 本
    expect(html.match(/data-testid="helio-body"/g)).toHaveLength(2);
    expect(html.match(/data-testid="helio-ring"/g)).toHaveLength(2);
    expect(html.match(/data-testid="helio-path"/g)).toHaveLength(1);
    expect(html.match(/data-testid="helio-mark"/g)).toHaveLength(2);
    expect(html).toContain(m.helio.mark.maneuver("Mars transfer", "地球"));
    expect(html).toContain(m.helio.mark.arrival("Mars transfer", "火星"));
    expect(html).toContain('data-testid="helio-satellite"');
    // 宇宙機は時刻とともに動く（区間の始め → 終わり）
    const cx = (time: number) =>
      render(heliocentricFixture, { time }).match(
        /data-testid="helio-satellite"[^>]*cx="([^"]+)"/,
      )?.[1];
    expect(cx(0)).toBeDefined();
    expect(cx(0)).not.toBe(cx(1_000_000));
    // 回転座標系の図とは別（太陽の向きの矢印は無い）
    expect(html).not.toContain('data-testid="rotating-plane"');
    expect(html).not.toContain('data-testid="helio-partner-arrow"');
  });

  it("日心のフレームが先頭なら、地球まわりの区間は選べるが、描くスイッチは出ない", () => {
    const [earth, sun] = helioMissionFixture.frames;
    if (!earth || !sun) throw new Error("fixture");
    const html = render({ ...helioMissionFixture, frames: [sun, earth] });
    expect(html).toContain('data-testid="helio-plane"');
    expect(html).toContain(m.around("地球"));
    expect(html).toContain(`aria-label="${m.phasePick("Early orbit")}"`);
    expect(html).not.toContain(`aria-label="${m.phaseShow("Early orbit")}"`);
    expect(html).toContain(`aria-label="${m.phaseShow("Cruise")}"`);
  });

  it("日心の読み出し: 蝕の行は出さず、太陽からの距離の範囲（API の整形）を出す", () => {
    const html = render(heliocentricFixture, { time: 500_000 });
    expect(html).toContain(m.readout.sunDistance);
    expect(html).toContain("1 AU – 1.52 AU");
    expect(html).not.toContain(m.readout.eclipse);
    expect(html).not.toContain(m.eclipse.umbra);
  });

  it("日心の 3D: 軌跡・輪・印・惑星の位置・太陽の球を渡し、格子線と太陽の向きは出さない。天体の名前を添える", () => {
    const html = render(heliocentricFixture, { dim: "3d", time: 500_000 });
    expect(html).toContain('data-testid="scene-stub"');
    expect(html).toContain('data-layers="1"');
    expect(html).toContain('data-rings="2"');
    expect(html).toContain('data-marks="2"');
    expect(html).toContain('data-bodies="2"');
    expect(html).toContain('data-central="yes"');
    expect(html).toContain('data-graticule="no"');
    expect(html).toContain('data-sun="no"');
    expect(html).toContain('data-satellite="yes"');
    expect(html).toContain(
      `data-names="太陽|地球|火星|${m.helio.mark.maneuver("Mars transfer", "地球")}|${m.helio.mark.arrival("Mars transfer", "火星")}"`,
    );
    expect(html).toContain('data-sight="clear"');
    expect(html).not.toContain('data-testid="helio-plane"');
  });

  it("地球への見通し: 太陽に隠れている間は線を破線にし、読み出しに出す。隠れていなければ見える", () => {
    const hidden = render(heliocentricFixture, { time: 50_000 });
    expect(hidden).toContain('data-testid="sight-line" data-blocked="true"');
    expect(hidden).toContain(`data-testid="viewer-earth-sight">${m.readout.earthHidden}</dd>`);
    const clear = render(heliocentricFixture, { time: 500_000 });
    expect(clear).toContain('data-testid="sight-line" data-blocked="false"');
    expect(clear).toContain(`data-testid="viewer-earth-sight">${m.readout.earthClear}</dd>`);
    expect(render(heliocentricFixture, { dim: "3d", time: 50_000 })).toContain(
      'data-sight="blocked"',
    );
    // 地球のまわりの軌道には出さない
    expect(render()).not.toContain('data-testid="viewer-earth-sight"');
  });

  it("点の間隔を広げた軌道の注記は、時刻を動かすフェーズだけでなく、描いているフェーズごとに名前つきで出す", () => {
    const base = orbitViewFixture.phases.find((p) => p.path);
    if (!base?.path) throw new Error("描けるフェーズが無い");
    const coarse_turn = {
      si: 0.16,
      value: 9.2,
      unit: "deg",
      dimension: "Angle",
      display: "9.2 deg",
    };
    const drawn = { ...base, path: { ...base.path, coarse_turn } };
    const view: OrbitView = {
      ...orbitViewFixture,
      phases: [
        { ...drawn, id: "P1", name: "First" },
        { ...drawn, id: "P2", name: "Second" },
      ],
    };
    const notes = (html: string) => html.split('data-testid="viewer-coarse"').slice(1);
    const both = notes(render(view));
    expect(both).toHaveLength(2);
    expect(both[0]).toContain(m.coarse("First", "9.2 deg"));
    expect(both[1]).toContain(m.coarse("Second", "9.2 deg"));
    expect(notes(render(view, { enabled: [1] }))).toHaveLength(1);
    expect(notes(render())).toHaveLength(0);
  });

  it("フェーズの一覧: 項目名は上に 1 回だけ出し、種類は全部同じなら見出しに、違うものがあれば行ごとに出す", () => {
    const base = orbitViewFixture.phases[0];
    if (!base) throw new Error("fixture has no phase");
    const count = (html: string, text: string) => html.split(text).length - 1;
    const listOf = (phases: OrbitView["phases"]) => {
      return renderToStaticMarkup(
        <PhaseList
          view={{ ...orbitViewFixture, phases }}
          frames={[{ ...earthFrame, phases: [0, 1] }]}
          frame={earthFrame}
          enabled={[0, 1]}
          current={0}
          design={undefined}
          onToggle={() => {}}
          onPick={() => {}}
        />,
      );
    };
    const same = listOf([base, { ...base, id: "B", name: "B" }]);
    expect(count(same, `<span>${m.altitude}</span>`)).toBe(1);
    expect(count(same, m.kind.orbit)).toBe(1);
    // 値の無い項目は「—」、どのフェーズにも無い項目は列ごと出さない
    const mixed = listOf([
      { ...base, duration: null },
      { ...base, id: "B", name: "B", kind: "transfer", period: null, duration: null },
    ]);
    expect(count(mixed, m.kind.orbit)).toBe(1);
    expect(count(mixed, m.kind.transfer)).toBe(1);
    expect(mixed).toContain("—");
    expect(mixed).not.toContain(`<span>${m.duration}</span>`);
    // 出さない列の幅は取らない（見出しと 2 行の値が同じ列の並び）
    expect(count(mixed, 'grid-template-columns:minmax(0,1.3fr) minmax(0,1fr)"')).toBe(3);
  });

  it("日付の無いマヌーバは、図に描かない旨と名前・ΔV を一覧の下に挙げる。無ければ出さない", () => {
    expect(render()).not.toContain('data-testid="undated-maneuvers"');
    const html = render({
      ...orbitViewFixture,
      undated_maneuvers: [
        ...(heliocentricFixture.phases[0]?.maneuvers ?? []),
        { id: "TRIM", name: "Trim burn", delta_v: null },
      ],
    });
    expect(html).toContain('data-testid="undated-maneuvers"');
    expect(html).toContain(m.undated);
    expect(html).toContain("Mars transfer");
    expect(html).toContain(`${m.deltaV} 3.6 km/s`);
    expect(html).toContain("Trim burn");
    // 描けるフェーズが無くても（軌道の入力が足りない・フェーズが無い）挙げる
    const phases = orbitViewFixture.phases.map((p) => ({ ...p, path: null }));
    for (const view of [
      { ...orbitViewFixture, phases },
      { ...orbitViewFixture, phases: [], frames: [] },
    ]) {
      expect(render(view)).not.toContain('data-testid="undated-maneuvers"');
      const empty = render({
        ...view,
        undated_maneuvers: [{ id: "TRIM", name: "Trim burn", delta_v: null }],
      });
      expect(empty).toContain('data-testid="undated-maneuvers"');
      expect(empty).toContain("Trim burn");
    }
  });

  it("日心の遷移のフェーズの一覧: 属するマヌーバを名前と API の整形済みの ΔV で挙げる", () => {
    const html = render(heliocentricFixture);
    expect(html).toContain('data-testid="phase-maneuvers"');
    expect(html).toContain("Mars transfer");
    expect(html).toContain(`${m.deltaV} 3.6 km/s`);
    // 地球まわりの区間にはマヌーバの一覧は無い
    expect(render()).not.toContain('data-testid="phase-maneuvers"');
  });

  it("高度を最も近いサンプルから出す。周回の番号と 1 周の送りは、何周もする 1 回限りの軌道だけ", () => {
    const once = render(orbitViewFixture, { time: 2000 });
    expect(once).toContain('data-testid="viewer-altitude">630 km</dd>');
    expect(once).not.toContain('data-testid="viewer-revolution"');
    expect(once).not.toContain(m.time.forward);

    const [first, ...rest] = orbitViewFixture.phases;
    if (!first?.path) throw new Error("the fixture has no path");
    const path = { ...first.path, repeats: false, revolution_starts_s: [0, 1500, 3000] };
    const many = { ...orbitViewFixture, phases: [{ ...first, path }, ...rest] };
    expect(render(many, { time: 2000 })).toContain('data-testid="viewer-revolution">2 / 3</dd>');
    const button = (html: string, label: string) =>
      html.match(new RegExp(`<button[^>]*aria-label="${label}"[^>]*>`))?.[0];
    const start = render(many, { time: 0 });
    expect(button(start, m.time.back)).toContain('disabled=""');
    expect(button(start, m.time.forward)).not.toContain('disabled=""');
    expect(button(render(many, { time: 4000 }), m.time.forward)).toContain('disabled=""');
  });

  it("描く期間を選べるのは何周もする 1 回限りの軌道だけ。範囲の外は淡く残し、図の縮尺は変えない", () => {
    const once = render(orbitViewFixture);
    expect(once).toContain(m.time.drawn.oneRevolution);
    expect(once).not.toContain(`<option value="five"`);

    const [first] = orbitViewFixture.phases;
    if (!first?.path) throw new Error("the fixture has no path");
    const path = { ...first.path, repeats: false, revolution_starts_s: [0, 1500, 3000] };
    const many = { ...orbitViewFixture, phases: [{ ...first, path }] };
    const at = (span: "all" | "one", time: number) =>
      render(many, { mode: "space", dim: "plane", span, time });
    const lines = (html: string) =>
      [...html.matchAll(/data-testid="inertial-path"[^>]*points="([^"]*)"/g)].map((x) => x[1]);
    const whole = lines(at("all", 2000));
    expect(whole).toHaveLength(1);
    expect(at("all", 2000)).not.toContain('data-testid="time-band-drawn"');
    // 全体の線は同じ座標のまま（縮尺が変わらない）で、時刻のまわりの 1 周が重なる
    const early = lines(at("one", 1000));
    const late = lines(at("one", 3000));
    expect(early[0]).toBe(whole[0]);
    expect(late[0]).toBe(whole[0]);
    expect(early[1]).not.toBe(late[1]);
    expect(at("one", 2000)).toContain('data-testid="time-band-drawn"');
  });

  it("地球まわりと日心の両方があれば、一覧を中心天体ごとに分け、描く中心天体は選んだフェーズで決まる", () => {
    const html = render(helioMissionFixture);
    expect(html.match(/data-testid="phase-group"/g)).toHaveLength(2);
    expect(html).toContain(m.around("地球"));
    expect(html).toContain(m.around("太陽"));
    // 初めは先頭のフレーム。描くスイッチは、図の中心天体のフェーズだけに出す
    expect(html).toContain('data-testid="orbit-3d"');
    expect(html).toContain(`aria-label="${m.phaseShow("Early orbit")}"`);
    expect(html).not.toContain(`aria-label="${m.phaseShow("Cruise")}"`);
    expect(html).toContain(`aria-label="${m.phasePick("Cruise")}"`);
    // 日心のフェーズを選ぶと、図も日心になる
    const cruise = render(helioMissionFixture, { selected: 1 });
    expect(cruise).toContain('data-testid="helio-plane"');
    expect(cruise).toContain(`aria-label="${m.phaseShow("Cruise")}"`);
    expect(cruise).not.toContain(`aria-label="${m.phaseShow("Early orbit")}"`);
  });

  it("軌道が 1 つも無ければ、その旨", () => {
    const html = render({ ...orbitViewFixture, frames: [], phases: [], eclipses: [] });
    expect(html).toContain(m.none);
  });

  it("API が回転座標系を出さなければ、見方の切り替えに回転座標系は出ない", () => {
    const html = render();
    expect(html).not.toContain(`>${fixed}</button>`);
  });

  it("API が回転座標系を出すと、3D・地上軌跡の隣に切り替えが増える（初めの表示は 3D のまま）", () => {
    const html = render(rotatingFixture);
    expect(html).toContain(`>${fixed}</button>`);
    expect(html).toContain('data-testid="orbit-3d"');
    expect(html).not.toContain('data-testid="rotating-plane"');
  });

  it("選んだ回転座標系に描く区間の軌道が 1 つも無いときは、空の図でなく理由を出す", () => {
    for (const dim of ["plane", "3d"] as const) {
      // 描く区間はあるが、回転座標系には載っていない（API が回転座標系の `phases` に入れなかった区間）
      const [first] = rotatingFixture.phases;
      const [frame] = rotatingFixture.frames;
      if (!first || !frame) throw new Error("fixture");
      const bare = {
        ...rotatingFixture,
        phases: [...rotatingFixture.phases, { ...first, id: "LATE" }],
        frames: [{ ...frame, phases: [...frame.phases, rotatingFixture.phases.length] }],
      };
      const html = render(bare, {
        mode: "rotating",
        enabled: [rotatingFixture.phases.length],
        dim,
      });
      expect(html).toContain(m.rotating.noPaths);
      expect(html).not.toContain('data-testid="rotating-plane"');
      expect(html).not.toContain('data-testid="orbit-3d"');
    }
  });

  it("回転座標系の平面: 軌跡・原点・太陽の向きの矢印・印の名前・衛星・軸の名前と、座標系の説明", () => {
    const html = render(rotatingFixture, { mode: "rotating", time: 1000 });
    expect(html).toContain('data-testid="rotating-plane"');
    expect(html).toContain(`aria-label="${m.rotating.plane}"`);
    // 描く区間は 1 つ（回転座標系にある区間だけ）
    expect(html.match(/data-testid="rotating-path"/g)).toHaveLength(1);
    expect(html).toContain('data-testid="rotating-satellite"');
    // 太陽は図の外（−x に 1.5e11 m）なので矢印。名前を添える
    expect(html).toContain('data-testid="rotating-partner-arrow"');
    expect(html).toContain(">太陽</text>");
    expect(html).toContain(">地球</text>");
    // 印は名前つき（API の印の名前）
    expect(html).toContain('data-testid="rotating-mark"');
    expect(html).toContain("Departure burn");
    // 月の軌道は、図に出すものに入れるまで描かない
    expect(html).not.toContain('data-testid="rotating-ring"');
    // 説明: 座標系の名前・原点・太陽が −x、1 周期だけの注記
    expect(html).toContain(m.rotating.captionAway("太陽–地球 回転座標系", "地球", "太陽"));
    expect(html).toContain(m.rotating.onePeriod("Early orbit"));
    expect(html).toContain(m.rotating.partnerDirection("太陽"));
    expect(html).not.toContain('data-testid="ground-track-map"');
  });

  it("月の軌道を図に出すと、輪を描き、図の範囲にも収まるので月の名前が出る", () => {
    const html = render(rotatingFixture, {
      mode: "rotating",
      time: 1000,
      shown: { companion: true },
    });
    expect(html).toContain('data-testid="rotating-ring"');
    expect(html).toContain(">月</text>");
  });

  it("慣性系の平面: 軌跡・中心天体・太陽の向きの矢印・衛星と、座標系の説明。地上局の凡例は出さない", () => {
    const html = render(orbitViewFixture, { dim: "plane", time: 1000 });
    expect(html).toContain('data-testid="inertial-plane"');
    expect(html.match(/data-testid="inertial-path"/g)).toHaveLength(1);
    expect(html).toContain('data-testid="inertial-satellite"');
    expect(html).toContain('data-testid="inertial-partner-arrow"');
    expect(html).toContain(">地球</text>");
    expect(html).toContain(m.inertial.caption);
    expect(html).not.toContain('data-testid="orbit-3d"');
    expect(html).not.toContain(m.legend.visibility);
  });

  it("地上軌跡では平面と 3D の選択を出さない。凡例はメニューで消せる", () => {
    const html = render(orbitViewFixture, { mode: "ground_track" });
    expect(html).not.toContain(`aria-label="${m.dims}"`);
    expect(html).toContain(m.legend.satellite);
    const bare = render(orbitViewFixture, { shown: { legend: false } });
    expect(bare).toContain(`aria-label="${m.dims}"`);
    expect(bare).not.toContain(m.legend.satellite);
  });

  it("描くフェーズが複数あるときだけ合わせ方を選べる。選んだフェーズに合わせると、ほかの広い軌道は図の範囲を決めない", () => {
    expect(render()).not.toContain(`aria-label="${m.fit.label}"`);
    const [near] = orbitViewFixture.phases;
    if (!near?.path) throw new Error("fixture");
    const far = {
      ...near,
      id: "FAR",
      name: "Far orbit",
      path: {
        ...near.path,
        position_m: near.path.position_m.map(
          ([x, y, z]) => [x * 100, y * 100, z * 100] as [number, number, number],
        ),
      },
    };
    const view = {
      ...orbitViewFixture,
      phases: [near, far],
      frames: [{ ...earthFrame, phases: [0, 1] }],
    };
    const gap = (fit: "current" | "all", selected: number) => {
      const html = render(view, { dim: "plane", time: 0, fit, selected });
      expect(html).toContain(`aria-label="${m.fit.label}"`);
      // 描く線は 2 本とも残り、選んだほうが最後（上）
      expect(html.match(/data-testid="inertial-path"/g)).toHaveLength(2);
      const cx = Number(html.match(/data-testid="inertial-satellite" cx="([^"]+)"/)?.[1]);
      // 原点の天体（図の中で最初の円。図の前のアイコンの円は除く）
      const plane = html.slice(html.indexOf('data-testid="inertial-plane"'));
      const x0 = Number(plane.match(/<circle cx="([^"]+)"/)?.[1]);
      return cx - x0;
    };
    // 選んだほうの半径は、合わせれば近くても遠くても同じ長さに描かれ、すべてに合わせると近いほうは縮む
    expect(gap("current", 0)).toBeCloseTo(gap("current", 1), 0);
    expect(gap("all", 0)).toBeLessThan(gap("current", 0) / 50);
  });

  it("回転座標系の平面: 月は時刻の位置に記号を描き、名前は窓の中のときだけ出す", () => {
    const html = render(rotatingFixture, { mode: "rotating", time: 1000 });
    expect(html).toContain('data-testid="rotating-body"');
    expect(html).not.toContain(">月</text>");
  });

  it("回転座標系の 3D: 軌跡・輪・印と、名前つきの天体（時刻の月）を渡し、格子線は描かない", () => {
    const html = render(rotatingFixture, { mode: "rotating", dim: "3d", time: 1000 });
    expect(html).toContain('data-testid="scene-stub"');
    expect(html).toContain('data-layers="1"');
    expect(html).toContain('data-rings="0"');
    expect(html).toContain('data-marks="1"');
    expect(html).toContain('data-names="地球|月|Departure burn"');
    expect(html).toContain('data-graticule="no"');
    expect(html).toContain('data-sun="yes"');
    expect(html).toContain('data-satellite="yes"');
    expect(html).not.toContain('data-testid="rotating-plane"');
  });

  it("描くフェーズを外すと、回転座標系でも案内を出す", () => {
    const html = render(rotatingFixture, { mode: "rotating", enabled: [] });
    expect(html).toContain(m.nothingShown);
    expect(html).not.toContain('data-testid="rotating-plane"');
  });
});
