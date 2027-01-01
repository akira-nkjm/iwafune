import { Link, useParams } from "react-router";
import { AnalysisCard } from "@/analysis/AnalysisCard";
import { AnalysisKpis } from "@/analysis/AnalysisKpis";
import { useAnalyses, useConditionAnalyses, useDesign } from "@/api/queries";
import { useT } from "@/i18n";
import { SkeletonPanel } from "@/kit/feedback/Loading";
import { QueryState } from "@/kit/feedback/QueryState";
import { PageTabs } from "@/kit/selection/PageTabs";
import { paths } from "@/lib/nav";
import { PageBody } from "@/shell/PageBody";
import { PageHeader } from "@/shell/PageHeader";
import { ConditionsSettings } from "./ConditionsSettings";
import { DecayPanel } from "./DecayPanel";
import { EclipseSeasonPanel } from "./EclipseSeasonPanel";
import { OrbitViewer } from "./orbit-viewer/OrbitViewer";

/**
 * 前提条件 / 軌道: 概要のタブ（軌道の設定と、軌道の話題の解析）と、ビューワーのタブ（ミッションの軌道の 3D・地上軌跡。`orbit-viewer/`）。
 * ビューワーは残りの高さに収める（ページをスクロールさせない）ので、`PageBody` を使わない。
 * 地上局と地上局ごとの可視は地上局のページ（`GroundPage`）。
 */
export function OrbitPage() {
  const t = useT();
  const m = t.conditions;
  const { tab } = useParams();
  const design = useDesign();
  const viewer = tab === "viewer";
  return (
    <>
      <PageHeader eyebrow={m.eyebrow} title={m.orbit} subtitle={m.orbitSubtitle} />
      <PageTabs
        tabs={[
          { to: paths.orbit(), label: m.orbitTabs.overview },
          { to: paths.orbit("viewer"), label: m.orbitTabs.viewer },
        ]}
      />
      {viewer ? (
        <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-6 py-4">
          <OrbitViewer />
        </div>
      ) : (
        <PageBody>
          <QueryState
            query={design}
            className="flex flex-col gap-4"
            skeleton={
              <>
                <SkeletonPanel lines={6} />
                <SkeletonPanel lines={4} />
              </>
            }
          >
            {(d) => <ConditionsSettings settings={d.settings} stations={d.stations} part="orbit" />}
          </QueryState>
          <p className="text-ink-3 text-sm">
            <Link to={paths.ground()} className="underline underline-offset-2 hover:text-ink">
              {m.visibilityOnGround}
            </Link>
          </p>
          <OrbitAnalyses />
        </PageBody>
      )}
    </>
  );
}

/** 軌道の話題の解析はカタログから引く。未登録なら何も表示しない。 */
function OrbitAnalyses() {
  const m = useT().conditions;
  const catalog = useConditionAnalyses("orbit");
  const states = useAnalyses(catalog.ids, null);
  const design = useDesign().data;
  if (catalog.error && catalog.entries.length === 0)
    return (
      <QueryState
        query={{ data: undefined, error: catalog.error, refetch: catalog.refetch }}
        skeleton={null}
        failure={(message) => m.cannotLoadAnalyses(message)}
      >
        {() => null}
      </QueryState>
    );
  if (catalog.entries.length === 0) return null;
  return (
    <>
      <AnalysisKpis entries={catalog.entries} states={states} loading={catalog.loading} />
      {states.map((state) => (
        <AnalysisCard
          key={state.id}
          state={state}
          entry={catalog.entries.find((e) => e.info.id === state.id)}
          design={design}
        >
          {state.id === "orbit.eclipse_season" && state.result?.status === "ok" && (
            <EclipseSeasonPanel result={state.result} design={design} />
          )}
          {state.id === "orbit.decay" && state.result?.status === "ok" && (
            <DecayPanel result={state.result} />
          )}
        </AnalysisCard>
      ))}
    </>
  );
}
