import { Fragment } from "react";
import type { ModeHeader, ModeLevels, System, SystemModesView } from "@/api/types";
import { useT } from "@/i18n";
import { SystemDot } from "@/kit/SystemDot";
import { cn } from "@/lib/cn";
import { nodeName } from "@/lib/design";
import type { DraftComputed } from "../draft/use-mode-draft-load";
import { ModeBudgetRows } from "./ModeBudgetRows";
import { ModeCell } from "./ModeCell";
import { ModeDuration } from "./ModeDuration";
import { ModeHeaderMenu } from "./ModeHeaderMenu";
import { ModeTiming } from "./ModeTiming";
import { STICKY } from "./matrix";
import { MatrixFocus } from "./matrix-focus";
import type { MatrixGroup, MatrixRow, OnCell } from "./matrix-rows";

/**
 * 「部品 × モード」の行列の表示。行（`matrixGroups` が作ったサブシステムごとの部品の行）と、足もとのバジェットを
 * 受け取って並べるだけ（問い合わせと行への変換は `useModeDraftLoad`・`matrixGroups`）。セルの間の矢印キーの移動は
 * `MatrixFocus` が受け持つ。スクロールしても読めるよう、見出しの行は上、部品の列は左、足もとの行は下に貼り付ける（STICKY）。
 */
export function ModesTable({
  modes,
  groups,
  view,
  system,
  levels,
  eclipse,
  onCell,
  drafted,
}: {
  /** 列（モード）の見出し */
  modes: ModeHeader[];
  eclipse: boolean;
  view: DraftComputed<SystemModesView | null>;
  system?: System;
  /** 部品ごとの列に出すもの（`modeLevels`。API が決める） */
  levels: ModeLevels;
  /** サブシステムごとの部品の行（`matrixGroups`） */
  groups: MatrixGroup[];
  /** セルを書き換えたとき（下書きにする） */
  onCell: OnCell;
  /** そのモードに未保存の編集があるか（あるあいだは名前を変えさせない） */
  drafted: (mode: string) => boolean;
}) {
  const tm = useT().modes;
  return (
    <table className="w-full border-separate border-spacing-0 text-sm">
      <thead className="text-ink-3 text-xs">
        <tr>
          <th scope="col" className={`${STICKY.corner} min-w-48 px-4 py-3 text-left font-medium`}>
            {tm.part}
          </th>
          <th scope="col" className={`${STICKY.head} min-w-36 px-3 py-3 text-right font-medium`}>
            {levels === "power_levels" ? tm.powerLevels : tm.states}
          </th>
          {modes.map((m, index) => (
            <th
              key={m.id}
              scope="col"
              title={m.description ?? undefined}
              className={`${STICKY.head} min-w-32 px-2 py-3 font-normal`}
            >
              <div className="flex items-center justify-center gap-1">
                <ModeName mode={m} definitions={!system} />
                {!system && (
                  <ModeHeaderMenu
                    mode={m}
                    previous={modes[index - 1]?.id}
                    next={modes[index + 1]?.id}
                    drafted={drafted(m.id)}
                  />
                )}
              </div>
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        <MatrixFocus>
          {groups.map((g) => (
            <Fragment key={g.group ?? ""}>
              {/* 系の見出しも部品の列に置く（表の幅いっぱいの 1 セルにすると、固定した列の境目の線がここで切れる） */}
              <tr>
                <th
                  scope="rowgroup"
                  className={cn(
                    STICKY.rowHead,
                    "whitespace-nowrap px-4 pt-4 pb-1 text-left font-medium text-ink-3 text-xs",
                  )}
                >
                  <span className="flex items-center gap-2">
                    <SystemDot system={g.group} />
                    {g.label}
                  </span>
                </th>
                <td colSpan={modes.length + 1} />
              </tr>
              {g.rows.map((r) => (
                <MatrixRowCells key={r.part} row={r} onCell={onCell} />
              ))}
            </Fragment>
          ))}
        </MatrixFocus>
      </tbody>
      {/* 系のタブは足もとの行（合計・収支）、設計のモードのページは API が返した合計の行だけ */}
      {(system || view.data) && (
        <tfoot className={`${STICKY.foot} bg-panel-2`} aria-busy={view.updating}>
          <ModeBudgetRows modes={modes} view={view} eclipse={eclipse} />
        </tfoot>
      )}
    </table>
  );
}

/** 列見出しのモードの名前と最長継続時間。日本語は設計に書いた表示名の下に ID、英語（と表示名が無いとき）は ID だけ */
function ModeName({ mode, definitions }: { mode: ModeHeader; definitions: boolean }) {
  const name = nodeName(mode);
  return (
    <div>
      <div className="font-medium text-ink">{name}</div>
      {name !== mode.id && <div className="font-mono text-[10px] text-ink-4">{mode.id}</div>}
      {definitions && <ModeDuration mode={mode} />}
      {definitions && mode.max_duration && <ModeTiming mode={mode} />}
    </div>
  );
}

/** 部品 1 つの行（部品の名前・電力レベル・モードごとのセル） */
function MatrixRowCells({ row, onCell }: { row: MatrixRow; onCell: OnCell }) {
  return (
    <tr>
      <th scope="row" className={`${STICKY.rowHead} px-4 py-1 text-left font-normal`}>
        <div className="font-mono text-xs">
          {row.part}
          {row.count > 1 ? ` ×${row.count}` : ""}
        </div>
        <div className="text-[10px] text-ink-4">{row.kind}</div>
      </th>
      <td
        className="num whitespace-nowrap px-3 py-1 text-right text-ink-3 text-xs"
        title={row.levelsTitle}
      >
        {row.levels}
      </td>
      {row.cells.map((c) => (
        <td key={c.mode} className="px-1 py-0.5">
          <ModeCell cell={c} onCell={onCell} />
        </td>
      ))}
    </tr>
  );
}
