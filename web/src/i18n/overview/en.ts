import { plural, verb } from "../plural";
import type { overviewJa } from "./ja";

export const overviewEn: typeof overviewJa = {
  overview: {
    title: "Overview",
    subtitle: (name: string, parts: number, modes: number, nets: number, cases: number) =>
      `${name} · ${plural(parts, "part")} · ${plural(modes, "mode")} · ${plural(nets, "net")} · ${plural(cases, "case")}`,
    massMargin: "Mass margin",
    massTotal: (v: string) => `Total ${v}`,
    massDryWet: (dry: string, wet: string) => `Dry ${dry} · wet ${wet}`,
    massBudget: "Mass budget",
    limit: (v: string) => `Limit ${v}`,
    consumption: (v: string) => `Load ${v}`,
    allInRange: "All within range",
    nodesToCheck: (n: number) => `${plural(n, "node")} ${verb(n, "needs", "need")} attention`,
    diagnostics: "Diagnostics",
    diagCounts: (e: number, w: number, i: number) =>
      `${plural(e, "error")} · ${plural(w, "warning")} · ${i} info`,
    seeAll: "See all",
    noProblems: "No problems",
    budgetError: (kind: string, msg: string) => `Cannot load the ${kind} budget: ${msg}`,
    budgetTitle: (label: string) => `${label} budget`,
    budgetRetention: (duration: string) => ` · Retention ${duration}`,
    budgetHarnessAllowance: "Harness allowance",
    budgetHarness: "Harness",
    budgetHarnessSoFar: (mass: string) =>
      `Harness records with a known mass: ${mass} in total. The larger harness allowance is used.`,
    budgetHarnessUncounted: (count: number, names: string) =>
      `${count} harness(es) without a known mass (not treated as 0; missing values in brackets): ${names}`,
    budgetMode: (mode: string) => ` · mode ${mode}`,
    budgetMargin: (v: string) => `Margin ${v}`,
    budgetLimit: (limit: string, margin: string) => `/ limit ${limit} (system margin ${margin})`,
    limitFrom: (id: string) => `Limit from requirement ${id} (edit it there)`,
    budgetDry: "Dry",
    budgetWet: "Wet",
    budgetTank: (id: string) => `Tank ${id}`,
    budgetTankMargin: (m: string) => `Volume margin ${m}`,
    budgetPropellant: "Propellant",
    propellantNone:
      "No propulsion system (maneuvers or propulsion parts), so propellant is not counted",
    propellantMissing: "Propulsion inputs are missing, so propellant is not counted",
    propellantFailed: (msg: string) =>
      `The propulsion analysis failed, so propellant is not counted: ${msg}`,
    unloadingUncounted: (tanks: string) =>
      `The RCS unloading propellant in ${tanks} cannot be computed and is not counted, so the wet mass is not confirmed. See propulsion.propellant, or write the tank load`,
    budgetOther: "(other)",
    budgetOtherTitle: "Parts without a system or part allocation",
    budgetUncounted: (count: number, names: string) =>
      `${count} part(s) without a value are not in the total (not treated as 0): ${names}`,
    note: (n: string) => `• ${n}`,
  },
};
