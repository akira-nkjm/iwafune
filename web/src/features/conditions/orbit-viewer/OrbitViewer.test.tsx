import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router";
import { describe, expect, it, vi } from "vitest";
import { getT } from "@/i18n";
import {
  earthFrame,
  heliocentricFixture,
  orbitViewFixture,
  rotatingFixture,
} from "@/test/orbit-view";
import type { ViewerInitial } from "./FrameViewer";
import { ViewerBody } from "./OrbitViewer";

// three.js の場面（WebGL）は node では描かない。渡された層と太陽・衛星の有無だけを印にする
vi.mock("./LazySpaceView", () => ({
  LazySpaceView: (p: {
    layers: unknown[];
    sun: unknown;
    satellite: unknown;
    extent: number;
    rings?: unknown[];
    marks?: unknown[];
    graticule?: boolean;
  }) => (
    <div
      data-testid="scene-stub"
      data-layers={p.layers.length}
      data-rings={p.rings?.length ?? 0}
      data-marks={p.marks?.length ?? 0}
      data-graticule={p.graticule === false ? "no" : "yes"}
      data-sun={p.sun ? "yes" : "no"}
      data-satellite={p.satellite ? "yes" : "no"}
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

  it("フェーズの一覧: 描ける区間は名前・種類・API の整形済みの周期・高度・期間とスイッチ、描けない区間は理由", () => {
    const html = render();
    expect(html).toContain(`aria-label="${m.phases}"`);
    // 描ける区間
    expect(html).toContain("Early orbit");
    expect(html).toContain(m.kind.orbit);
    for (const text of ["67 min", "620 km – 630 km"]) expect(html).toContain(text);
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
    expect(html).toContain(m.lon);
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

  it("日心のフレームだけなら、日心の表示はまだない旨", () => {
    const html = render(heliocentricFixture);
    expect(html).toContain(m.heliocentric);
    expect(html).not.toContain('data-testid="orbit-3d"');
  });

  it("軌道が 1 つも無ければ、その旨", () => {
    const html = render({ ...orbitViewFixture, frames: [], phases: [], eclipses: [] });
    expect(html).toContain(m.none);
  });

  it("API が回転座標系を出さなければ、見方の切り替えに回転座標系は出ない", () => {
    const html = render();
    expect(html).not.toContain(`>${m.rotating.view}</button>`);
  });

  it("API が回転座標系を出すと、3D・地上軌跡の隣に切り替えが増える（初めの表示は 3D のまま）", () => {
    const html = render(rotatingFixture);
    expect(html).toContain(`>${m.rotating.view}</button>`);
    expect(html).toContain('data-testid="orbit-3d"');
    expect(html).not.toContain('data-testid="rotating-plane"');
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
    // 月の輪は初めの窓（軌跡に合わせる）では図の外だが、輪の線は図に載っている（切り替えで収める）
    expect(html).toContain('data-testid="rotating-ring"');
    expect(html).toContain(m.rotating.fitPaths);
    // 説明: 座標系の名前・原点・太陽が −x、1 周期だけの注記
    expect(html).toContain(m.rotating.captionAway("太陽–地球 回転座標系", "地球", "太陽"));
    expect(html).toContain(m.rotating.onePeriod("Early orbit"));
    expect(html).toContain(m.rotating.partnerDirection("太陽"));
    expect(html).not.toContain('data-testid="ground-track-map"');
  });

  it("回転座標系の 3D: 軌跡・輪・印を渡し、格子線は描かない", () => {
    const html = render(rotatingFixture, { mode: "rotating", rotatingDim: "3d", time: 1000 });
    expect(html).toContain('data-testid="scene-stub"');
    expect(html).toContain('data-layers="1"');
    expect(html).toContain('data-rings="1"');
    expect(html).toContain('data-marks="1"');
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
