import { Pencil, Plus, Trash2 } from "lucide-react";
import { useEnumLabel } from "@/api/labels";
import type { JointView, PartRow } from "@/api/types";
import { useT } from "@/i18n";
import { PropertyList } from "@/kit/detail/PropertyList";
import { PropertyRow } from "@/kit/detail/PropertyRow";
import { useDialogs } from "@/kit/detail/use-dialogs";
import { Button } from "@/ui/button";
import { JointDialog, RemoveJointDialog } from "./JointDialog";

/** 関節の 1 行（値は API が返した書き方のまま。使わない欄は出さない） */
function Row({ label, value }: { label: string; value: string }) {
  return (
    <PropertyRow label={label}>
      <span className="num font-mono">{value}</span>
    </PropertyRow>
  );
}

/**
 * 関節: 軸（部品の座標系）・則・向ける方向・一定の角度・可動範囲・角速度の上限の表示と、追加・編集・外す操作（`fune part joint`）。
 * 形態やモードの則の上書きは表示だけ（書くのは `fune part joint --configuration`・`--mode`）。
 * 関節の無い部品は、書かれた姿勢のままだと静かに知らせて「関節を足す」を出す。
 */
export function JointSection({ part }: { part: PartRow }) {
  const t = useT().components.joint;
  const enumLabel = useEnumLabel();
  const dialogs = useDialogs<"edit" | "remove">();
  const joint: JointView | undefined = part.joint;
  return (
    <>
      <PropertyList>
        {joint ? (
          <>
            <PropertyRow label={t.law}>{enumLabel("joint_law", joint.law)}</PropertyRow>
            <Row label={t.axis} value={joint.axis} />
            {joint.track !== undefined && <Row label={t.track} value={joint.track} />}
            {joint.angle !== undefined && <Row label={t.angle} value={joint.angle} />}
            <PropertyRow label={t.range}>
              {joint.range !== undefined ? (
                <span className="num font-mono">{joint.range}</span>
              ) : (
                <span className="text-ink-3">{t.rangeNone}</span>
              )}
            </PropertyRow>
            {joint.max_rate !== undefined && <Row label={t.maxRate} value={joint.max_rate} />}
            {joint.overrides?.map((o) => {
              const label =
                "configuration" in o.site
                  ? t.inConfiguration(o.site.configuration)
                  : t.inMode(o.site.mode);
              return (
                <PropertyRow key={label} label={label}>
                  {enumLabel("joint_law", o.law)}{" "}
                  <span className="num font-mono">{o.law === "fixed" ? o.angle : o.track}</span>
                </PropertyRow>
              );
            })}
          </>
        ) : (
          <p className="px-3 py-2 text-ink-3 text-xs">{t.none}</p>
        )}
        <div className="flex flex-wrap items-center justify-end gap-2 px-3 py-1.5">
          {joint ? (
            <>
              <Button size="sm" variant="outline" onClick={() => dialogs.show("edit")}>
                <Pencil size={13} />
                {t.edit}
              </Button>
              <Button size="sm" variant="outline" onClick={() => dialogs.show("remove")}>
                <Trash2 size={13} />
                {t.remove}
              </Button>
            </>
          ) : (
            <Button size="sm" variant="outline" onClick={() => dialogs.show("edit")}>
              <Plus size={13} />
              {t.add}
            </Button>
          )}
        </div>
      </PropertyList>
      {dialogs.current === "edit" && <JointDialog {...dialogs.props} part={part} joint={joint} />}
      {dialogs.current === "remove" && <RemoveJointDialog {...dialogs.props} part={part} />}
    </>
  );
}
