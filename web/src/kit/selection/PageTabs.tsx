import { Link, NavLink } from "react-router";
import { useT } from "@/i18n";
import { cn } from "@/lib/cn";

export interface PageTab {
  to: string;
  label: string;
  count?: number;
  /** 選ばれているか（URL の検索部分で切り替えるタブ用。無ければ道筋で決める） */
  active?: boolean;
}

/** ページ内のタブ（下線）。URL（道筋か `?view=` などの検索部分）に載るので、タブを開いたまま共有・再読み込みできる */
export function PageTabs({ tabs, className }: { tabs: readonly PageTab[]; className?: string }) {
  return (
    <nav
      aria-label={useT().shell.tabs}
      className={cn(
        "flex gap-1 overflow-x-auto overflow-y-hidden border-line border-b px-6",
        className,
      )}
    >
      {tabs.map((t) => (
        <Tab key={t.to} tab={t} />
      ))}
    </nav>
  );
}

const tabClass = (current: boolean) =>
  cn(
    "-mb-px flex h-9 items-center gap-1.5 whitespace-nowrap border-b-2 px-2.5 text-[13px] transition-colors",
    current ? "border-accent font-medium text-ink" : "border-transparent text-ink-3 hover:text-ink",
  );

function TabBody({ tab }: { tab: PageTab }) {
  return (
    <>
      {tab.label}
      {tab.count !== undefined && (
        <span className="num rounded-full bg-panel-2 px-1.5 text-2xs text-ink-3">{tab.count}</span>
      )}
    </>
  );
}

/**
 * 1 つのタブ。`active` が無ければ道筋で決める（NavLink が `aria-current` を付ける）。
 * `active` があるとき（同じ道筋で検索部分だけが違うタブ）は、NavLink は道筋だけで判定して全部を現在にするので、
 * 選ばれている 1 つだけに自分で `aria-current` を付ける
 */
function Tab({ tab }: { tab: PageTab }) {
  if (tab.active === undefined)
    return (
      <NavLink to={tab.to} end className={({ isActive }) => tabClass(isActive)}>
        <TabBody tab={tab} />
      </NavLink>
    );
  return (
    <Link
      to={tab.to}
      aria-current={tab.active ? "page" : undefined}
      className={tabClass(tab.active)}
    >
      <TabBody tab={tab} />
    </Link>
  );
}
