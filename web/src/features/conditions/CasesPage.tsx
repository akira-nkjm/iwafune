import { Pencil } from "lucide-react";
import { useState } from "react";
import { useDesign } from "@/api/queries";
import type { CaseView, DesignView } from "@/api/types";
import { useT } from "@/i18n";
import { Empty } from "@/kit/feedback/Empty";
import { SkeletonPanel } from "@/kit/feedback/Loading";
import { QueryState } from "@/kit/feedback/QueryState";
import { Panel } from "@/kit/panel/Panel";
import { DataTable } from "@/kit/table/DataTable";
import { Td } from "@/kit/table/Td";
import { Th } from "@/kit/table/Th";
import { PageBody } from "@/shell/PageBody";
import { PageHeader } from "@/shell/PageHeader";
import { Button } from "@/ui/button";
import { AddCaseButton } from "./AddCaseButton";
import { CaseActions } from "./CaseActions";
import { CaseEpochDialog } from "./CaseEpochDialog";
import { CasePhaseDialog } from "./CasePhaseDialog";
import { CasesFromGeometryButton } from "./CasesFromGeometryDialog";
import { OpenWithMenu } from "./OpenWithMenu";
import { useCaseFocus } from "./use-case-focus";

/** 前提条件 / 解析ケース: cases/ の一覧。各系のページをそのケースで開ける */
export function CasesPage() {
  const m = useT().conditions;
  const design = useDesign();
  return (
    <>
      <PageHeader
        eyebrow={m.eyebrow}
        title={m.cases}
        subtitle={m.casesSubtitle}
        actions={
          <>
            <AddCaseButton design={design.data} />
            <CasesFromGeometryButton design={design.data} />
          </>
        }
      />
      <PageBody>
        <QueryState query={design} skeleton={<SkeletonPanel lines={5} />}>
          {(d) => (d.cases.length === 0 ? <Empty>{m.noCases}</Empty> : <CasesTable design={d} />)}
        </QueryState>
      </PageBody>
    </>
  );
}

/** ケースの表。最後の列は、行の操作と、そのケースで開く系のページへのメニュー */
function CasesTable({ design: d }: { design: DesignView }) {
  const m = useT().conditions;
  const [editing, setEditing] = useState<CaseView | null>(null);
  const [editingEpoch, setEditingEpoch] = useState<CaseView | null>(null);
  const settle = useCaseFocus(d.cases);
  return (
    <Panel pad={false}>
      <DataTable
        head={
          <>
            <Th>ID</Th>
            <Th>{m.name}</Th>
            <Th>{m.description}</Th>
            <Th>{m.modes}</Th>
            <Th>{m.phase}</Th>
            <Th>{m.epoch}</Th>
            <Th>{m.caseActions.actions}</Th>
          </>
        }
      >
        {d.cases.map((c) => (
          <tr key={c.id} data-case={c.id}>
            {/* ファイルの場所は ID のツールチップに出す（列にすると表が画面の幅を超える） */}
            <Td mono>
              <span title={c.file}>{c.id}</span>
            </Td>
            <Td>{c.label}</Td>
            <Td className="min-w-[14rem] max-w-[22rem] whitespace-normal text-ink-2">
              {c.description ?? "—"}
            </Td>
            <Td mono>{c.modes.join(" → ")}</Td>
            <Td mono>
              <span className="flex items-center gap-1">
                {c.phase ?? "—"}
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label={m.setPhase}
                  onClick={() => setEditing(c)}
                >
                  <Pencil size={13} />
                </Button>
              </span>
            </Td>
            <Td mono>
              <span className="flex items-center gap-1">
                {c.epoch ?? "—"}
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label={m.setEpoch}
                  onClick={() => setEditingEpoch(c)}
                >
                  <Pencil size={13} />
                </Button>
              </span>
            </Td>
            <Td>
              <div className="flex items-center gap-1.5">
                <CaseActions kase={c} onSettled={(to) => settle(c, to)} />
                <OpenWithMenu kase={c} defs={d.defs} />
              </div>
            </Td>
          </tr>
        ))}
      </DataTable>
      {editing && (
        <CasePhaseDialog
          kase={editing}
          phases={d.phases}
          onOpenChange={(open) => !open && setEditing(null)}
        />
      )}
      {editingEpoch && (
        <CaseEpochDialog
          kase={editingEpoch}
          onOpenChange={(open) => !open && setEditingEpoch(null)}
        />
      )}
    </Panel>
  );
}
