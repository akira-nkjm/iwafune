import { useEnumLabel } from "@/api/labels";
import type { EclipseSeasonOutput } from "@/api/types";
import { useT } from "@/i18n";
import { Formatted } from "@/quantity/Formatted";

/**
 * 中心天体のほかの天体の影を含む蝕（月周回なら地球、地球周回なら月の影）の一覧。探索と時間の計算は API（`parent_shadow`）。
 * ここは並べるだけで、影を落とした天体の名前は語彙（`central_body`）から引く。その天体が無い軌道（地球以外の惑星の周回）では何も出さない。
 */
export function ParentEclipseList({ output }: { output: EclipseSeasonOutput }) {
  const m = useT().conditions;
  const label = useEnumLabel();
  const search = output.parent_shadow;
  if (!search) return null;
  return (
    <div className="space-y-2">
      <h3 className="font-medium text-sm">
        {m.parentEclipses} · {search.bodies.map((b) => label("central_body", b)).join(" · ")}
      </h3>
      {search.events.length === 0 ? (
        <p className="text-ink-3 text-xs">{m.parentEclipsesNone}</p>
      ) : (
        <table className="w-full text-left text-xs">
          <thead className="text-ink-3">
            <tr>
              <th>{m.parentEclipseStart}</th>
              <th>{m.parentEclipseDuration}</th>
              <th>{m.parentEclipseShadow}</th>
              <th>{m.parentEclipseUmbra}</th>
              <th>{m.parentEclipseBy}</th>
            </tr>
          </thead>
          <tbody>
            {search.events.map((e) => (
              <tr key={e.start}>
                <td className="num">{e.start}</td>
                <td>
                  <Formatted si={e.duration} dimension="Time" fallback={String(e.duration)} />
                </td>
                <td>
                  <Formatted
                    si={e.parent_shadow}
                    dimension="Time"
                    fallback={String(e.parent_shadow)}
                  />
                </td>
                <td>
                  <Formatted
                    si={e.parent_umbra}
                    dimension="Time"
                    fallback={String(e.parent_umbra)}
                  />
                </td>
                <td>{e.shadowed_by.map((b) => label("central_body", b)).join(" · ")}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}
