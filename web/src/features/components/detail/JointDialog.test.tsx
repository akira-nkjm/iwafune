import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import type { CommandText, JointView, Op, PartRow } from "@/api/types";
import { getT } from "@/i18n";
import { fixture } from "@/test/fixture";
import { JointDialog, RemoveJointDialog } from "./JointDialog";

const state = vi.hoisted(() => ({ error: null as string | null }));

vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));
// 打った引数を Op にするのは service（from_command）。ここは引数をそのまま Op の代わりに見る
vi.mock("@/api/ops", () => ({
  useCommandOps: (c: CommandText | null) => ({
    ops: c as unknown as Op[] | null,
    error: state.error,
  }),
}));
vi.mock("@/api/labels", () => ({
  useEnumOptions: () => [
    { value: "sun_tracking", label: "sun_tracking（太陽追尾）" },
    { value: "fixed", label: "fixed（固定）" },
  ],
}));
vi.mock("@/ops/use-op-check", () => ({
  useOpCheck: () => ({ failed: false, previewError: null, ok: true, pending: false, result: null }),
}));
vi.mock("@/ops/OpDialog", () => ({
  OpDialog: ({
    ops,
    title,
    summary,
    confirmLabel,
    children,
  }: {
    ops: Op[] | null;
    title: string;
    summary: string;
    confirmLabel?: string;
    children?: ReactNode;
  }) => (
    <div
      data-ops={JSON.stringify(ops)}
      data-title={title}
      data-summary={summary}
      data-confirm={confirmLabel}
    >
      {children}
    </div>
  ),
}));

const part: PartRow = { ...fixture.parts[0]!, id: "SAP_PY" };
const joint: JointView = {
  law: "sun_tracking",
  axis: "0 1 0",
  track: "1 0 0",
  range: "-170 .. 170 deg",
};

const render = (j?: JointView) =>
  renderToStaticMarkup(<JointDialog part={part} joint={j} open onOpenChange={() => {}} />);

it("追加: 則は API の選択肢の先頭から始まり、軸が空の間は確定できない（Op が無い）", () => {
  const html = render();
  expect(html).toContain('data-title="SAP_PY に関節を足す"');
  expect(html).toContain('data-ops="null"');
  expect(html).toContain(">sun_tracking（太陽追尾）</option>");
  expect(html).toContain(">fixed（固定）</option>");
  // 先頭の則は追尾なので、向ける方向の欄が出て、角度の欄は出ない
  expect(html).toContain("向ける方向");
  expect(html).not.toContain('id="joint-angle"');
});

it("編集: 今の値を入れて開き、何も直さないうちは確定できない", () => {
  const html = render(joint);
  expect(html).toContain('data-title="SAP_PY の関節を編集"');
  expect(html).toContain('data-confirm="保存"');
  expect(html).toContain('value="0 1 0"');
  expect(html).toContain('value="1 0 0"');
  expect(html).toContain('value="-170 .. 170 deg"');
  expect(html).toContain('data-ops="null"');
});

it("固定の関節は角度の欄を出し、向ける方向の欄は出さない", () => {
  const html = render({ law: "fixed", axis: "0 0 1", angle: "30 deg" });
  expect(html).toContain('id="joint-angle"');
  expect(html).toContain('value="30 deg"');
  expect(html).not.toContain('id="joint-track"');
});

it("service が返した読み方の誤りは、席（role=status）に出す", () => {
  state.error = "Cannot read as a vector: a b";
  const html = render(joint);
  state.error = null;
  expect(html).toContain("Cannot read as a vector: a b");
  expect(html).toContain('role="status"');
});

it("外す: 確認のダイアログは part_joint の remove を Op の代わりに持つ", () => {
  const html = renderToStaticMarkup(<RemoveJointDialog part={part} open onOpenChange={() => {}} />);
  expect(html).toContain('data-title="SAP_PY の関節を外す"');
  expect(html).toContain("&quot;remove&quot;:true");
  expect(html).toContain('data-confirm="外す"');
});

it("軸の読み方の誤りは、軸の入力欄に関連付けて示す", () => {
  state.error = "axis must be a 3-vector";
  const html = render();
  state.error = null;
  expect(html).toMatch(/id="joint-axis"[^>]*aria-describedby="joint-error"/);
  expect(html).toMatch(/id="joint-error"[^>]*role="status"|role="status"[^>]*id="joint-error"/);
});
