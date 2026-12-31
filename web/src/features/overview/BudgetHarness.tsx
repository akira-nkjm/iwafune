import type { BudgetView, QuantityView } from "@/api/types";
import { useT } from "@/i18n";

/**
 * 記録したハーネスのうち、合計に出ない分を知らせる: 見込みのほうが大きくて使わなかった記録の質量と、
 * 値が書かれていなくて質量が分からない線（0 とはみなしていない）。どちらも無ければ何も出さない。
 */
export function BudgetHarnessNote({
  records,
  allowance,
}: {
  records: BudgetView["harness_records"];
  allowance: QuantityView | null;
}) {
  const t = useT().overview;
  if (!records) return null;
  const unknown = records.uncounted.map((h) => `${h.label} (${h.needs.join(", ")})`).join(", ");
  return (
    <>
      {allowance && (
        <p className="mt-3 text-[11px] text-ink-3">{t.budgetHarnessSoFar(records.mass.display)}</p>
      )}
      {records.uncounted.length > 0 && (
        <p className="mt-3 text-[11px] text-ink-3">
          {t.budgetHarnessUncounted(records.uncounted.length, unknown)}
        </p>
      )}
    </>
  );
}
