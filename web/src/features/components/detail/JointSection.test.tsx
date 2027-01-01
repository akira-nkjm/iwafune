import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import type { JointView, PartRow } from "@/api/types";
import { getT } from "@/i18n";
import { fixture } from "@/test/fixture";
import { JointSection } from "./JointSection";

vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));
vi.mock("@/api/labels", () => ({
  useEnumLabel: () => (_ty: string, value: string) => (value === "fixed" ? "固定" : "太陽追尾"),
}));

const base: PartRow = { ...fixture.parts[0]!, id: "SAP_PY" };
const render = (joint?: JointView) =>
  renderToStaticMarkup(<JointSection part={{ ...base, joint }} />);

it("関節が無い部品は、静かな一行と「関節を足す」だけを出す", () => {
  const html = render();
  expect(html).toContain("関節はありません");
  expect(html).toContain("関節を足す");
  expect(html).not.toContain("外す");
  expect(html).not.toContain("編集");
});

it("追尾する関節は、則・軸・向ける方向・範囲を API の書き方のまま出し、編集と外すを出す", () => {
  const html = render({
    law: "sun_tracking",
    axis: "0 1 0",
    track: "1 0 0",
    range: "-170 .. 170 deg",
  });
  expect(html).toContain("太陽追尾");
  expect(html).toContain(">0 1 0<");
  expect(html).toContain(">1 0 0<");
  expect(html).toContain(">-170 .. 170 deg<");
  expect(html).toContain("編集");
  expect(html).toContain("外す");
  expect(html).not.toContain("関節を足す");
  // 追尾の関節に角度の行は無い
  expect(html).not.toContain(">角度<");
});

it("固定の関節は角度を出し、範囲が無ければ「制限なし」と出す", () => {
  const html = render({ law: "fixed", axis: "0 0 1", angle: "30 deg" });
  expect(html).toContain("固定");
  expect(html).toContain(">30 deg<");
  expect(html).toContain("制限なし");
  expect(html).not.toContain("向ける方向");
});

it("形態とモードの則の上書きを、書いた場所ごとに 1 行で、API の順に出す", () => {
  const html = render({
    law: "sun_tracking",
    axis: "0 1 0",
    track: "1 0 0",
    overrides: [
      { site: { configuration: "STOWED" }, law: "fixed", angle: "0 deg" },
      { site: { mode: "SAFE" }, law: "sun_tracking", track: "-1 0 0" },
    ],
  });
  const at = (s: string) => html.indexOf(s);
  expect(at("形態 STOWED での則")).toBeGreaterThan(at(">1 0 0<"));
  expect(at(">0 deg<")).toBeGreaterThan(at("形態 STOWED での則"));
  expect(at("モード SAFE での則")).toBeGreaterThan(at(">0 deg<"));
  expect(at(">-1 0 0<")).toBeGreaterThan(at("モード SAFE での則"));
});

it("上書きの則が使わない欄が残っていても、則が使う値だけを出す", () => {
  const html = render({
    law: "sun_tracking",
    axis: "0 1 0",
    track: "1 0 0",
    overrides: [
      { site: { mode: "SAFE" }, law: "fixed", track: "0 0 1", angle: "30 deg" },
      { site: { mode: "NOMINAL" }, law: "sun_tracking", track: "-1 0 0", angle: "45 deg" },
    ],
  });
  expect(html).toContain(">30 deg<");
  expect(html).toContain(">-1 0 0<");
  expect(html).not.toContain(">0 0 1<");
  expect(html).not.toContain(">45 deg<");
});
