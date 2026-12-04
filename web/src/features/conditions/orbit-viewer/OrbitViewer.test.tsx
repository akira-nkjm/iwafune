import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router";
import { describe, expect, it, vi } from "vitest";
import { getT } from "@/i18n";
import { earthFrame, heliocentricFixture, orbitViewFixture } from "@/test/orbit-view";
import type { ViewerInitial } from "./FrameViewer";
import { ViewerBody } from "./OrbitViewer";

// three.js の場面（WebGL）は node では描かない。渡された層と太陽・衛星の有無だけを印にする
vi.mock("./LazySpaceView", () => ({
  LazySpaceView: (p: { layers: unknown[]; sun: unknown; satellite: unknown; extent: number }) => (
    <div
      data-testid="scene-stub"
      data-layers={p.layers.length}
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
});
