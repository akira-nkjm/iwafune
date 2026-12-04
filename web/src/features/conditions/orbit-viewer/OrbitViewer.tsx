import { useQuery } from "@tanstack/react-query";
import { useCallback, useMemo, useState } from "react";
import { q, useDesign } from "@/api/queries";
import type { CentralBody, DesignView, OrbitView, OrbitViewFrame } from "@/api/types";
import { useT } from "@/i18n";
import { Empty } from "@/kit/feedback/Empty";
import { SkeletonPanel } from "@/kit/feedback/Loading";
import { QueryState } from "@/kit/feedback/QueryState";
import { FrameViewer, type ViewerInitial } from "./FrameViewer";
import { PhaseList } from "./PhaseList";
import { hasHeliocentricFrame, isViewable, viewableIndices, viewerFrames } from "./view-model";

/**
 * ビューワーのタブ: ミッションの軌道（`GET /orbit/view`）を、フェーズの一覧・3D・地上軌跡・時刻の操作で見せる。
 * 物理は計算せず、API のサンプルを描くだけ。日心の見方は次の段階（今は出さずに、その旨を添える）。
 */
export function OrbitViewer() {
  const t = useT().conditions.viewer;
  const view = useQuery(q.orbitView());
  const design = useDesign().data;
  return (
    <QueryState
      query={view}
      failure={t.failed}
      skeleton={
        <>
          <SkeletonPanel lines={6} />
          <SkeletonPanel lines={4} />
        </>
      }
      className="flex flex-col gap-4"
    >
      {(v) => <ViewerBody view={v} design={design} />}
    </QueryState>
  );
}

/** 表示できるフレームを選ぶ（中心天体ごと）。何も描けなければ理由の表示 */
export function ViewerBody({
  view,
  design,
  initial,
}: {
  view: OrbitView;
  design: DesignView | undefined;
  initial?: ViewerInitial;
}) {
  const frames = useMemo(() => viewerFrames(view), [view]);
  const [central, setCentral] = useState<CentralBody | null>(null);
  const frame: OrbitViewFrame | undefined = frames.find((f) => f.central === central) ?? frames[0];
  const drawable = frames.some((f) => viewableIndices(view, f).length > 0);
  const pick = useCallback((c: CentralBody) => setCentral(c), []);
  if (!frame || !drawable) return <ViewerEmpty view={view} design={design} />;
  // 中心天体を替えたら、状態（描くフェーズ・時刻・見方）を作り直す
  return (
    <FrameViewer
      key={frame.central}
      view={view}
      frame={frame}
      frames={frames}
      onFrame={pick}
      design={design}
      initial={initial}
    />
  );
}

/** 描けるフェーズが無いときの表示: 描けない理由（不足入力と直し方・サンプルの失敗）、日心だけなら日心の表示はまだない旨 */
function ViewerEmpty({ view, design }: { view: OrbitView; design: DesignView | undefined }) {
  const m = useT().conditions.viewer;
  const reasons = view.phases
    .map((_, i) => i)
    .filter((i) => {
      const p = view.phases[i];
      return p !== undefined && !isViewable(p);
    });
  const heliocentric = hasHeliocentricFrame(view);
  if (reasons.length === 0 && !heliocentric) return <Empty>{m.none}</Empty>;
  return (
    <div className="flex flex-col gap-3">
      {reasons.length > 0 && (
        <>
          <p className="text-ink-3 text-sm">{m.empty}</p>
          <div className="max-w-xl">
            <PhaseList
              view={view}
              indices={reasons}
              enabled={[]}
              current={null}
              design={design}
              onToggle={noop}
              onPick={noop}
            />
          </div>
        </>
      )}
      {heliocentric && <p className="text-ink-3 text-sm">{m.heliocentric}</p>}
    </div>
  );
}

function noop() {}
