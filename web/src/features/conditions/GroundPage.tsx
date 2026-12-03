import { useQuery } from "@tanstack/react-query";
import { AnalysisCard } from "@/analysis/AnalysisCard";
import { ResultTable } from "@/analysis/ResultTable";
import { analysisOutput } from "@/api/analysis-output";
import { q, useAnalyses, useDesign } from "@/api/queries";
import { useT } from "@/i18n";
import { analysisTitle } from "@/i18n/analysis-names";
import { SkeletonPanel } from "@/kit/feedback/Loading";
import { QueryState } from "@/kit/feedback/QueryState";
import { TablePanel } from "@/kit/table/TablePanel";
import { PageBody } from "@/shell/PageBody";
import { PageHeader } from "@/shell/PageHeader";
import { ConditionsSettings } from "./ConditionsSettings";
import { AddStationButton } from "./StationDialogs";

/** 前提条件 / 地上局: 地上局の設定（API の `stations` の `group`）と、地上局ごとの可視（comm.visibility） */
export function GroundPage() {
  const t = useT();
  const m = t.conditions;
  const design = useDesign();
  const visibilityId = "comm.visibility";
  const [vis] = useAnalyses([visibilityId], null);
  const entry = useQuery(q.analyses()).data?.find((e) => e.info.id === visibilityId);
  const d = design.data;
  const stations = analysisOutput(vis?.result, "comm.visibility")?.stations ?? [];
  return (
    <>
      <PageHeader
        eyebrow={m.eyebrow}
        title={m.ground}
        subtitle={m.groundSubtitle}
        actions={<AddStationButton />}
      />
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
          {(d) => <ConditionsSettings settings={d.settings} stations={d.stations} part="ground" />}
        </QueryState>
        {stations.length > 0 && (
          <TablePanel
            title={m.visibilityPerStation}
            caption={analysisTitle(entry?.info, visibilityId)}
          >
            <ResultTable
              rows={stations}
              at={["stations"]}
              dims={vis?.result?.dims}
              labels={vis?.result?.labels}
              columns={vis?.result?.table_columns}
            />
          </TablePanel>
        )}
        {vis && <AnalysisCard state={vis} entry={entry} design={d} />}
      </PageBody>
    </>
  );
}
