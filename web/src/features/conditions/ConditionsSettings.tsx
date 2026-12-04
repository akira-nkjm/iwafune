import type { GroundStationView, SettingView } from "@/api/types";
import { SettingsTable } from "@/features/project/SettingsTable";
import { useT } from "@/i18n";
import { Empty } from "@/kit/feedback/Empty";
import { Panel } from "@/kit/panel/Panel";
import { PanelHeader } from "@/kit/panel/PanelHeader";
import { TablePanel } from "@/kit/table/TablePanel";
import { StationActions } from "./StationDialogs";

/**
 * 前提条件の設定（API の `scope` が conditions のもの）を、まとまり（`group`）ごとの表に。
 * 軌道のページは地上局以外のまとまり（軌道・打ち上げ）、地上局のページは地上局のまとまりだけを出す。
 * どれが地上局のまとまりかは API の `stations` の `group` で決める（文字列は分解しない）。
 */
export function ConditionsSettings({
  settings,
  stations,
  part,
}: {
  settings: readonly SettingView[];
  stations: readonly GroundStationView[];
  part: "orbit" | "ground";
}) {
  const m = useT().conditions;
  const stationGroups = new Set(stations.map((s) => s.group));
  const isStation = (group: string) => stationGroups.has(group);
  const conditions = settings.filter(
    (s) => s.scope === "conditions" && isStation(s.group) === (part === "ground"),
  );
  // 設定を 1 つも書いていない地上局もカードを出す（名前の変更・削除ができるように）
  const groups = [
    ...new Set([
      ...conditions.map((s) => s.group),
      ...(part === "ground" ? stations.map((s) => s.group) : []),
    ]),
  ];
  if (groups.length === 0)
    return (
      <Panel>
        <PanelHeader title={m.conditionsSettings} caption={m.conditionsSettingsCaption} />
        <Empty>{part === "ground" ? m.noStationSettings : m.noConditionsSettings}</Empty>
      </Panel>
    );
  return (
    <div className="grid gap-4 xl:grid-cols-2">
      {groups.map((g) => {
        const list = conditions.filter((s) => s.group === g);
        const label = list.find((s) => s.field === "label");
        // 地上局のまとまりには名前の変更と削除
        const station = stations.find((s) => s.group === g);
        return (
          <TablePanel
            key={g}
            title={label?.display ?? station?.id ?? g}
            right={station && <StationActions station={station} />}
            caption={<span className="font-mono">{list[0]?.file ?? station?.file ?? g}</span>}
          >
            {list.length > 0 ? (
              <SettingsTable settings={list} grouped />
            ) : (
              <Empty>{m.stations.noValues}</Empty>
            )}
          </TablePanel>
        );
      })}
    </div>
  );
}
