import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { keys } from "@/api/keys";
import type { AocsAnalysisState, AocsModeView, MissingInput } from "@/api/types";
import { getT, setLang } from "@/i18n";
import { fixture, qv } from "@/test/fixture";
import { AocsModeCard, AocsModeDetails, AocsModes } from "./AocsModes";
import { Attitude } from "./Attitude";

vi.mock("@/i18n", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/i18n")>();
  return { ...actual, useT: () => actual.getT() };
});
const header = {
  id: "NOMINAL",
  label: "NOMINAL",
  file: "modes/NOMINAL.toml",
  description: null,
  max_duration: qv(45, "min", "Time", 2700),
  when: null,
  start: null,
};

const ok: AocsAnalysisState = { status: "ok", verdict: "ok", missing: [], error: null };
const item: AocsModeView = {
  attitude: {
    law: "sun_pointing",
    fields: [
      { field: "law", path: "analysis.aocs.law.NOMINAL.law", text: "sun_pointing" },
      { field: "axis", path: "analysis.aocs.law.NOMINAL.axis", text: "0 0 1" },
    ],
    axes: [
      { body: "[0, 0, 1]", target: "太陽", target_en: "Sun" },
      { body: "[1, 0, 0]", target: "軌道面の法線", target_en: "Orbit normal" },
    ],
    overridden_by: null,
  },
  devices: [
    {
      role: "reaction_wheel",
      label: "RW",
      label_en: "RW",
      active_count: 2,
      total_count: 3,
      devices: [
        {
          part: "RW_X",
          active: true,
          states: [{ state: "peak", count: 2, fraction: qv(25, "%", "Fraction", 0.25) }],
        },
        {
          part: "RW_OFF",
          active: false,
          states: [{ state: "off", count: 1, fraction: qv(100, "%", "Fraction", 1) }],
        },
        { part: "UNKNOWN", active: null, states: [] },
      ],
    },
  ],
  eclipse_devices: [],
  momentum_per_orbit: qv(7.25, "mN m s", "AngularMomentum"),
  unloads_per_day: qv(3.5, "", "Dimensionless"),
  unload_times: [{ means: "mtq", label: "MTQ", label_en: "MTQ", time: qv(120, "s", "Time") }],
  rw: ok,
  unloading: ok,
  sensor_fov: { ...ok, verdict: "warning" },
};

/** 姿勢則の欄が選択肢に使う語彙（API の `labels.enum`）を足した defs。 */
function defsWithVocabulary() {
  const entry = (label: string, label_en: string) => ({ label, label_en });
  return {
    ...fixture.defs,
    labels: {
      ...fixture.defs.labels,
      enum: {
        attitude_law: {
          sun_pointing: entry("太陽指向", "Sun pointing"),
          body_pointing: entry("天体指向", "Body pointing"),
        },
        central_body: { earth: entry("地球", "Earth"), moon: entry("月", "Moon") },
        attitude_reference: {
          sun: entry("太陽", "Sun"),
          velocity: entry("進行方向", "Along track"),
        },
      },
      enum_order: {
        attitude_law: ["sun_pointing", "body_pointing"],
        central_body: ["earth", "moon"],
        attitude_reference: ["sun", "velocity"],
      },
    },
  };
}

type View = "card" | "connected" | "details" | "editor";

function render(
  value = item,
  lang: "ja" | "en" = "ja",
  view: View = "card",
  viewOf: { modes?: boolean; missing?: MissingInput[] } = {},
) {
  // モードの無い設計は、設計のモードも API の応答の `modes` も空
  const { modes = true, missing = [] } = viewOf;
  const design = modes ? fixture : { ...fixture, modes: { ...fixture.modes, modes: [] } };
  setLang(lang);
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  qc.setQueryData(keys.defs, defsWithVocabulary());
  qc.setQueryData(keys.systemModes("aocs", "[]"), {
    system: "aocs",
    modes: modes ? [{ id: header.id, sunlit: {}, eclipse: {}, aocs: value }] : [],
    missing,
  });
  return renderToStaticMarkup(
    <MemoryRouter>
      <QueryClientProvider client={qc}>
        {view === "connected" && <AocsModes design={design} />}
        {view === "card" && <AocsModeCard design={fixture} header={header} item={value} />}
        {view === "details" && <AocsModeDetails design={fixture} item={value} />}
        {view === "editor" && <Attitude item={value.attitude} />}
      </QueryClientProvider>
    </MemoryRouter>,
  );
}

afterEach(() => setLang("ja"));

const idle = {
  role: "magnetorquer" as const,
  label: "MTQ",
  label_en: "MTQ",
  active_count: 0,
  total_count: 3,
  devices: [],
};

describe("AOCS mode cards", () => {
  it("shows only the compared values on the card: duration, law line, role chips and three values", () => {
    const html = render({ ...item, devices: [...item.devices, idle] });
    for (const text of [
      "45 min",
      "[0, 0, 1]",
      "太陽",
      "RW",
      "2/3",
      "MTQ",
      "0/3",
      "7.25 mN m s",
      "3.5",
    ]) {
      expect(html).toContain(text);
    }
    expect(html).toContain(getT().verdict.warning);
    expect(html).toContain(getT().systems.aocsModes.edit);
    expect(html).toContain('aria-expanded="false"');
    expect(html).toContain('data-idle="true"');
    expect(html).toContain("border-dashed");
    // 詳細（部品ごとの状態・MTQ のアンロード時間）と編集欄は閉じている
    expect(html).not.toContain("RW_X");
    expect(html).not.toContain("120 s");
    expect(html).not.toContain('aria-label="analysis.aocs.law.NOMINAL.law"');
    expect(html).not.toContain("<table");
  });
  it("opens per-device states, inactive and unknown devices and analysis states in the details", () => {
    const html = render(item, "ja", "details");
    for (const text of ["RW_X", "peak", "25 %", "120 s", "7.25 mN m s"]) {
      expect(html).toContain(text);
    }
    expect(html).toContain("opacity-50");
    expect(html).toContain(getT().systems.aocsModes.unknownState);
    expect(html).toContain(getT().systems.aocsModes.sensorFov);
  });
  it("lists the unload time of every means the analysis produced, with the means label from the API", () => {
    const rcs = {
      means: "rcs" as const,
      label: "RCS（最悪の向き）",
      label_en: "RCS (worst direction)",
      time: qv(40, "s", "Time"),
    };
    const html = render({ ...item, unload_times: [rcs] }, "ja", "details");
    expect(html).toContain("RCS（最悪の向き）");
    expect(html).toContain("40 s");
    expect(html).not.toContain("120 s");
    const both = render({ ...item, unload_times: [...item.unload_times, rcs] }, "en", "details");
    expect(both).toContain("RCS (worst direction)");
    expect(both).toContain("120 s");
    expect(both).toContain("40 s");
    const none = render({ ...item, unload_times: [] }, "ja", "details");
    expect(none).not.toContain("120 s");
  });
  it("shows the group of parts without a role (role null) as a chip", () => {
    const other = {
      role: null,
      label: "その他",
      label_en: "Other",
      active_count: 1,
      total_count: 1,
      devices: [],
    };
    const html = render({ ...item, devices: [...item.devices, other] });
    expect(html).toContain("その他");
    expect(render({ ...item, devices: [other] }, "en")).toContain("Other");
  });
  it("keeps the axis diagram and SetText editing fields in the law editor", () => {
    const html = render(item, "ja", "editor");
    expect(html).toContain("軌道面の法線");
    expect(html).toContain('aria-label="analysis.aocs.law.NOMINAL.law"');
    expect(html).toContain('aria-label="analysis.aocs.law.NOMINAL.axis"');
  });
  it("puts the basis note once above the cards and lays them out in a row", () => {
    const html = render(item, "ja", "connected");
    expect(html).toContain("7.25 mN m s");
    expect(html.split(getT().systems.aocsModes.basis)).toHaveLength(2);
    expect(html).toContain("xl:grid-cols-4");
  });
  it("lists the values that cannot be read in a design without modes", () => {
    const missing = [
      { path: "RW_X.max_momentum", part: "RW_X", target: null, reason: "momentum", fixes: [] },
    ];
    const unreadable = render(item, "ja", "connected", { modes: false, missing });
    const readable = render(item, "ja", "connected", { modes: false });
    expect(unreadable).toContain("RW_X.max_momentum");
    expect(readable).not.toContain("RW_X.max_momentum");
    for (const html of [unreadable, readable]) {
      expect(html).toContain(getT().systems.aocsModes.empty);
      expect(html).not.toContain("7.25 mN m s");
    }
  });
  it("renders English labels and targets", () => {
    const html = render(item, "en");
    expect(html).toContain("Sun");
    expect(html).toContain("Max duration");
    expect(html).toContain("FoV verdict");
    expect(html).toContain("Details");
    expect(render(item, "en", "editor")).toContain("Orbit normal");
  });
  it("distinguishes missing and failed analyses from numeric values and successful verdicts", () => {
    const html = render({
      ...item,
      momentum_per_orbit: null,
      unloads_per_day: null,
      rw: {
        status: "missing_inputs",
        verdict: null,
        error: null,
        missing: [
          { path: "analysis.aocs.law.NOMINAL", part: null, target: null, reason: "law", fixes: [] },
        ],
      },
      sensor_fov: { status: "failed", verdict: null, missing: [], error: "Invalid attitude" },
    });
    expect(html).toContain(getT().systems.status.missing_inputs);
    expect(html).toContain(getT().systems.status.failed);
    expect(html).not.toContain("7.25 mN m s");
  });
  it("lists missing inputs and errors in the details", () => {
    const html = render(
      {
        ...item,
        rw: {
          status: "missing_inputs",
          verdict: null,
          error: null,
          missing: [
            {
              path: "analysis.aocs.law.NOMINAL",
              part: null,
              target: null,
              reason: "law",
              fixes: [],
            },
          ],
        },
        sensor_fov: { status: "failed", verdict: null, missing: [], error: "Invalid attitude" },
      },
      "ja",
      "details",
    );
    expect(html).toContain("analysis.aocs.law.NOMINAL");
    expect(html).toContain("Invalid attitude");
  });

  describe("body pointing editor", () => {
    const bodyItem: AocsModeView = {
      ...item,
      attitude: {
        law: "body_pointing",
        fields: [
          { field: "law", path: "analysis.aocs.law.NOMINAL.law", text: "body_pointing" },
          { field: "target", path: "analysis.aocs.law.NOMINAL.target", text: "earth" },
          { field: "axis", path: "analysis.aocs.law.NOMINAL.axis", text: "0 0 1" },
          { field: "secondary", path: "analysis.aocs.law.NOMINAL.secondary", text: "1 0 0" },
          {
            field: "secondary_reference",
            path: "analysis.aocs.law.NOMINAL.secondary_reference",
            text: "sun",
          },
        ],
        axes: [
          { body: "[0, 0, 1]", target: "地球", target_en: "Earth" },
          { body: "[1, 0, 0]", target: "太陽", target_en: "Sun" },
        ],
        overridden_by: null,
      },
    };
    const selected = (html: string, path: string) => {
      const select = html.match(new RegExp(`<select[^>]*aria-label="${path}"[^>]*>.*?</select>`));
      return select?.[0] ?? "";
    };

    it("offers the target body and the secondary reference as selects with the saved value chosen", () => {
      const html = render(bodyItem, "en", "editor");
      const target = selected(html, "analysis.aocs.law.NOMINAL.target");
      expect(target).toContain('value="earth"');
      expect(target).toContain('value="moon"');
      expect(target).toContain('<option value="earth" selected="">earth (Earth)</option>');
      const reference = selected(html, "analysis.aocs.law.NOMINAL.secondary_reference");
      expect(reference).toContain("Along track");
      expect(reference).toContain('<option value="sun" selected="">sun (Sun)</option>');
      expect(html).toContain("Secondary axis reference");
    });

    it("shows a saved value that is not in the vocabulary as it is", () => {
      const odd: AocsModeView = {
        ...bodyItem,
        attitude: {
          ...bodyItem.attitude,
          fields: bodyItem.attitude.fields.map((f) =>
            f.field === "target" ? { ...f, text: "atlantis" } : f,
          ),
        },
      };
      const target = selected(render(odd, "en", "editor"), "analysis.aocs.law.NOMINAL.target");
      expect(target).toContain('<option value="atlantis" selected="">atlantis</option>');
    });

    it("labels the primary and secondary targets in both languages", () => {
      expect(render(bodyItem, "ja", "editor")).toContain("地球");
      expect(render(bodyItem, "en", "editor")).toContain("Earth");
    });
  });

  describe("フェーズが姿勢則を上書きしているモード", () => {
    const overridden: AocsModeView = {
      ...item,
      attitude: { ...item.attitude, overridden_by: "SAFE_HOLD" },
    };

    it("カードの「編集」は設計の欄へ書かせず、上書きしているフェーズを示す", () => {
      const html = render(overridden, "ja", "card");
      expect(html).not.toContain(getT().systems.aocsModes.editLawOf(header.id));
      expect(html).toContain(getT().systems.aocsModes.overriddenBy("SAFE_HOLD"));
      // 上書きが無ければ、これまでどおり編集できる
      expect(render(item, "ja", "card")).toContain(getT().systems.aocsModes.editLawOf(header.id));
    });
  });
});
