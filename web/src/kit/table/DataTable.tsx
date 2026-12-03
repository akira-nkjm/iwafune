import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/** 密な表（ヘッダ帯は panel-2、行はヘアライン）。行は <tr>、セルは Th / Td */
export function DataTable({
  head,
  children,
  className,
  stickyHead,
  compact,
}: {
  head: ReactNode;
  children: ReactNode;
  className?: string;
  /** スクロールする器の中でヘッダを固定する */
  stickyHead?: boolean;
  /** 長い値を折り返す密な表。数と単位は量の表示部品がまとめる。 */
  compact?: boolean;
}) {
  return (
    <div className={cn("min-w-0 overflow-auto", className)}>
      <table
        className={cn(
          "w-full caption-bottom border-collapse text-md",
          compact &&
            "[&>thead>tr>th]:px-1.5 [&>tbody>tr>td]:px-1.5 [&>thead>tr>th]:whitespace-normal [&>tbody>tr>td]:whitespace-normal [&>thead>tr>th]:[overflow-wrap:anywhere] [&>tbody>tr>td]:[overflow-wrap:anywhere]",
        )}
      >
        <thead className={cn(stickyHead && "sticky top-0 z-10")}>
          <tr className="border-line border-y bg-panel-2">{head}</tr>
        </thead>
        <tbody className="[&_tr]:border-line-soft [&_tr]:border-b [&_tr:last-child]:border-b-0">
          {children}
        </tbody>
      </table>
    </div>
  );
}
