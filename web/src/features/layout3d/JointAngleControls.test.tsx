import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import type { JointMotionView } from "@/api/types";
import { getT } from "@/i18n";
import { JointAngleControls } from "./JointAngleControls";

vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));

const render = (joint: Partial<JointMotionView>, angle = 0) =>
  renderToStaticMarkup(
    <JointAngleControls
      joint={{ pivot: [0, 0, 0], axis: [0, 0, 1], ...joint }}
      angle={angle}
      onChange={() => {}}
    />,
  );

it("スライダーは書かれた可動範囲で動き、範囲が無ければ 1 周", () => {
  expect(render({ range: [-Math.PI / 2, Math.PI / 4] })).toContain('min="-90" max="45"');
  expect(render({})).toContain('min="-180" max="180"');
});

it("fixed の関節だけ、書かれた角度を見るボタンを出す", () => {
  expect(render({ fixed_angle: Math.PI / 6 })).toContain("書かれた角度（30°）");
  expect(render({ fixed_angle: 0 })).not.toContain("書かれた角度");
  expect(render({})).not.toContain("書かれた角度");
});
