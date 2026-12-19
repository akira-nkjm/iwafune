import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { AttrInput } from "@/api/types";
import { ValueField } from "./CatalogAddValue";

const choice: AttrInput = {
  kind: "choice",
  choices: [
    { value: "a", label: "A", label_en: null },
    { value: "b", label: "B", label_en: null },
  ],
};

describe("ValueField（選ぶ欄）", () => {
  it("選んだ値を欄に出す（プレースホルダーへ戻さない）", () => {
    const html = renderToStaticMarkup(
      <ValueField input={choice} dimension={null} label="v" value="b" onChangeValid={() => {}} />,
    );
    expect(html).toMatch(/<option value="b" selected="">/);
  });
});
