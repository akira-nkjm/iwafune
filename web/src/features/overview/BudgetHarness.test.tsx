import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { BudgetView, QuantityView } from "@/api/types";
import { dictionaries } from "@/i18n";
import { BudgetHarnessNote } from "./BudgetHarness";

const o = dictionaries.ja.overview;
const qty = (display: string) => ({ display }) as QuantityView;

function html(records: BudgetView["harness_records"], allowance: QuantityView | null) {
  return renderToStaticMarkup(<BudgetHarnessNote records={records} allowance={allowance} />);
}

describe("記録したハーネスの注記", () => {
  it("記録が無い、または全部を合計に使ったときは何も出さない", () => {
    expect(html(null, qty("277 g"))).toBe("");
    expect(html({ mass: qty("300 g"), used: true, uncounted: [] }, null)).toBe("");
  });

  it("見込みを使ったときは、記録の質量を添える", () => {
    const text = html({ mass: qty("9.41 g"), used: false, uncounted: [] }, qty("277 g"));
    expect(text).toContain(o.budgetHarnessSoFar("9.41 g"));
  });

  it("質量が分からない線を、足りない値と一緒に並べる", () => {
    const uncounted = [{ harness: "H_X", label: "線 X", needs: ["length", "wire"] }];
    const text = html({ mass: qty("0 g"), used: false, uncounted }, null);
    expect(text).toContain(o.budgetHarnessUncounted(1, "線 X (length, wire)"));
    expect(text).not.toContain(o.budgetHarnessSoFar("0 g"));
  });
});
