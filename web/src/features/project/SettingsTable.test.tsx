import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { type SettingRow, SettingsTable } from "./SettingsTable";

const vector: SettingRow = {
  key: "conditions.orbit.position",
  field: "position",
  value: { type: "vector", x: 6778, y: 0, z: 0, unit: "km", si: [6778000, 0, 0], frame: null },
  display: "(6778 km, 0 km, 0 km)",
  file: null,
  choices: [],
};

const render = (rows: SettingRow[]) =>
  renderToStaticMarkup(
    <QueryClientProvider client={new QueryClient()}>
      <SettingsTable settings={rows} />
    </QueryClientProvider>,
  );

describe("設定の表", () => {
  it("保存済みのベクトルも編集欄で出す（打った文字列を service が読む）", () => {
    const html = render([vector]);
    expect(html).toContain("<input");
    expect(html).toContain('value="6778 0 0 km"');
    expect(html).toContain('aria-label="conditions.orbit.position"');
  });
});
