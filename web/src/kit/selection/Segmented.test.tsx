import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Segmented, segmentedStep } from "./Segmented";

const options = [
  { value: "a", label: "A" },
  { value: "b", label: "B" },
  { value: "c", label: "C" },
] as const;

describe("Segmented のキーボード（ラジオグループの作法）", () => {
  it("Tab で止まるのは選ばれた 1 つだけ（残りは tabindex=-1）", () => {
    const out = renderToStaticMarkup(
      <Segmented options={options} value="b" onChange={() => {}} label="x" />,
    );
    const tabIndexes = out.match(/tabindex="-?\d"/g);
    expect(tabIndexes).toEqual(['tabindex="-1"', 'tabindex="0"', 'tabindex="-1"']);
  });

  it("何も選ばれていなければ、最初の 1 つに止まる", () => {
    const out = renderToStaticMarkup(
      <Segmented options={options} value={null} onChange={() => {}} label="x" />,
    );
    expect(out.match(/tabindex="-?\d"/g)).toEqual([
      'tabindex="0"',
      'tabindex="-1"',
      'tabindex="-1"',
    ]);
  });

  it("矢印キーで前後に動き、端では反対の端へ回る。Home/End は両端", () => {
    expect(segmentedStep(3, 0, "ArrowRight")).toBe(1);
    expect(segmentedStep(3, 0, "ArrowDown")).toBe(1);
    expect(segmentedStep(3, 2, "ArrowRight")).toBe(0);
    expect(segmentedStep(3, 0, "ArrowLeft")).toBe(2);
    expect(segmentedStep(3, 1, "ArrowUp")).toBe(0);
    expect(segmentedStep(3, 1, "Home")).toBe(0);
    expect(segmentedStep(3, 1, "End")).toBe(2);
    expect(segmentedStep(3, 1, "Enter")).toBeNull();
  });
});
