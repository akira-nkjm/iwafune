import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import type { ModeHeader } from "@/api/types";
import { getT } from "@/i18n";
import { ModeHeaderMenu } from "./ModeHeaderMenu";

vi.mock("@/api/ops", () => ({ useCommandText: () => ({ mutate: vi.fn(), isPending: false }) }));
vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));
// メニューは閉じていると中身を描かないので、中身をそのまま並べる
vi.mock("@/ui/dropdown-menu", () => {
  const Pass = ({ children }: { children?: unknown }) => <>{children as never}</>;
  return {
    DropdownMenu: Pass,
    DropdownMenuTrigger: Pass,
    DropdownMenuContent: ({ children }: { children?: unknown }) => <div>{children as never}</div>,
    DropdownMenuLabel: ({ children }: { children?: unknown }) => (
      <p data-slot="label">{children as never}</p>
    ),
    DropdownMenuItem: ({
      children,
      disabled,
      title,
    }: {
      children?: unknown;
      disabled?: boolean;
      title?: string;
    }) => (
      <button type="button" disabled={disabled} title={title}>
        {children as never}
      </button>
    ),
  };
});

const mode = { id: "NOMINAL", file: "modes/NOMINAL.toml" } as unknown as ModeHeader;
const render = (drafted: boolean) =>
  renderToStaticMarkup(<ModeHeaderMenu mode={mode} previous="A" next="B" drafted={drafted} />);

describe("モードの見出しのメニュー", () => {
  it("下書きがあれば名前の変更を無効にし、理由を操作できる場所（メニュー内の文）に出す", () => {
    const t = getT().modes.menu;
    const html = render(true);
    expect(html).toMatch(new RegExp(`<button[^>]*disabled=""[^>]*>${t.rename}</button>`));
    // 無効な項目の title だけでは、マウスを載せられない・タッチでは読めない
    expect(html).toContain(`<p data-slot="label">${t.renameBlocked}</p>`);
  });
  it("下書きが無ければ名前の変更は使え、理由の文も出さない", () => {
    const t = getT().modes.menu;
    const html = render(false);
    expect(html).not.toMatch(new RegExp(`<button[^>]*disabled=""[^>]*>${t.rename}</button>`));
    expect(html).not.toContain(t.renameBlocked);
  });
});
