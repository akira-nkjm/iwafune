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
  /**
   * 長い値を通常の改行位置で折り返す密な表（英語の語や `_` でつないだ ID は途中で切らない）。数と単位は量の表示部品がまとめる。
   * 日本語は、見出しでは語の途中で切らず、本文では文字の間で折り返すことがある。
   * 折り返さない短い列は Th / Td の `nowrap`、語の途中でも切ってよい長いパスは Td の `breakAnywhere` で示す。
   */
  compact?: boolean;
}) {
  return (
    <div className={cn("min-w-0 overflow-auto", className)}>
      <table
        className={cn(
          "w-full caption-bottom border-collapse text-md",
          compact &&
            "[&>thead>tr>th]:px-1.5 [&>tbody>tr>td]:px-1.5 [&>thead>tr>th]:whitespace-normal [&>thead>tr>th]:break-keep [&>tbody>tr>td]:whitespace-normal",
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
