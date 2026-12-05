import { plural } from "../plural";
import type { projectJa } from "./ja";

export const projectEn: typeof projectJa = {
  project: {
    eyebrow: "Project",
    diagnostics: "Diagnostics",
    diagSubtitle: (e: number, w: number, i: number) =>
      `${plural(e, "error")} · ${plural(w, "warning")} · ${i} info`,
    filterBySeverity: "Filter by severity",
    cannotLoadDiagnostics: (msg: string) => `Cannot load diagnostics: ${msg}`,
    noDiagnostics: "No matching diagnostics",
    settings: "Settings",
    data: {
      title: "External data",
      ephemeris: { de440: "Ephemeris: DE440", analytic: "Ephemeris: analytic" },
      installed: "Installed",
      cached: "Cached",
      missing: "Missing",
      fetching: "Fetching…",
      fetch: "Fetch",
      fetchedAt: (at: string) => `fetched ${at}`,
    },
    projectPanel: "Project",
    name: "Name",
    root: "Location",
    branch: "Branch",
    notGit: "(not a git repository)",
    revision: "Revision",
    schema: "Schema version",
    groups: {
      conditions: { title: "Conditions", caption: "conditions/ — orbit, ground stations, period" },
      analysis: { title: "Analysis", caption: "analysis/ — settings of each subsystem analysis" },
      budget: { title: "Budget", caption: "budget/ — allocations and margin policy" },
    },
    noSettings: "No settings",
    unset: "Not set",
    choiceUnknown: (value: string) => `${value} (not in the design)`,
    unsetSummary: (path: string) => `Clear ${path}`,
    key: "Key",
    value: "Value",
    file: "File",
  },
};
