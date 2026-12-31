import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { q, useDesign } from "@/api/queries";
import type { DesignView, OrbitView } from "@/api/types";
import { useT } from "@/i18n";
import { Empty } from "@/kit/feedback/Empty";
import { SkeletonPanel } from "@/kit/feedback/Loading";
import { QueryState } from "@/kit/feedback/QueryState";
import { FrameViewer, type ViewerInitial } from "./FrameViewer";
import { PhaseList, UndatedManeuvers } from "./PhaseList";
import { viewableIndices, viewerFrames } from "./view-model";

/**
 * ビューワーのタブ: ミッションの軌道（`GET /orbit/view`）を、フェーズの一覧・3D・地上軌跡・時刻の操作で見せる。
 * 物理は計算せず、API のサンプルを描くだけ。太陽が中心のフェーズは日心の見方（黄道面と 3D）。中心天体は選んだフェーズで決まる。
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

/** 描けるフェーズがあればビューワー、無ければ理由の表示 */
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
  const drawable = frames.some((f) => viewableIndices(view, f).length > 0);
  if (!drawable) return <ViewerEmpty view={view} design={design} />;
  return <FrameViewer view={view} frames={frames} design={design} initial={initial} />;
}

/** 描けるフェーズが無いときの表示: 描けない理由（不足入力と直し方・サンプルの失敗）と、日付の無いマヌーバ */
function ViewerEmpty({ view, design }: { view: OrbitView; design: DesignView | undefined }) {
  const m = useT().conditions.viewer;
  if (view.phases.length === 0)
    return (
      <div className="flex flex-col gap-3">
        <Empty>{m.none}</Empty>
        <div className="max-w-xl">
          <UndatedManeuvers view={view} />
        </div>
      </div>
    );
  return (
    <div className="flex flex-col gap-3">
      <p className="text-ink-3 text-sm">{m.empty}</p>
      <div className="max-w-xl space-y-3">
        <PhaseList
          view={view}
          frames={viewerFrames(view)}
          frame={undefined}
          enabled={[]}
          current={null}
          design={design}
          onToggle={noop}
          onPick={noop}
        />
        <UndatedManeuvers view={view} />
      </div>
    </div>
  );
}

function noop() {}
