import { useEnumLabel } from "@/api/labels";
import type { CasterWindows } from "@/api/types";
import { useT } from "@/i18n";
import { toneVar } from "@/lib/tone";

type Shadows = readonly CasterWindows[] | undefined;
type Phase = "umbra" | "penumbra";

/** 影の色: 中心天体の影は灰、ほかの天体の影（月の周回の地球）は紫 */
export const shadowColor = (s: CasterWindows) =>
  s.central ? "var(--color-ink-4)" : toneVar.violet;

/** グラフで見える段だけを返す。幅のない区間（1 サンプルだけ）と、本影と同じ区間にしかない半影は見えない。 */
export function visiblePhases(s: CasterWindows): Phase[] {
  const umbras = s.umbra.filter((w) => w.end > w.start);
  const penumbra = s.outer.some(
    (w) => w.end > w.start && !umbras.some((u) => u.start <= w.start && w.end <= u.end),
  );
  return [
    ...(penumbra ? (["penumbra"] as const) : []),
    ...(umbras.length > 0 ? (["umbra"] as const) : []),
  ];
}

/** 影の帯の凡例。中心天体のほかにも影を落とす天体があるときは、どの天体の影かを書く。 */
export function ShadowLegend({ shadows }: { shadows: Shadows }) {
  const m = useT().modes;
  const label = useEnumLabel();
  const named = (shadows ?? []).some((s) => !s.central);
  const items = (shadows ?? []).flatMap((s) =>
    visiblePhases(s).map((phase) => {
      const text = phase === "umbra" ? m.umbra : m.penumbra;
      return {
        key: `${s.caster}:${phase}`,
        text: named ? m.shadowOf(label("central_body", s.caster), text) : text,
        color: shadowColor(s),
        opacity: phase === "umbra" ? 0.5 : 0.2,
      };
    }),
  );
  if (items.length === 0) return null;
  return (
    <div className="flex flex-wrap items-center gap-3 text-ink-3 text-xs">
      {items.map((i) => (
        <span key={i.key} className="flex items-center gap-1.5">
          <span
            aria-hidden="true"
            className="inline-block size-2.5 rounded-sm"
            style={{ backgroundColor: i.color, opacity: i.opacity }}
          />
          {i.text}
        </span>
      ))}
    </div>
  );
}
