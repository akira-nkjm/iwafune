import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/** 表のセル。数値は右寄せ・等幅 */
export function Td({
  children,
  align = "left",
  className,
  colSpan,
  mono,
  nowrap,
  breakAnywhere,
}: {
  children?: ReactNode;
  align?: "left" | "right" | "center";
  className?: string;
  colSpan?: number;
  mono?: boolean;
  /** 密な表（DataTable の compact）でも折り返さない短い値（記号・日付など） */
  nowrap?: boolean;
  /** 区切りの無い長い値（ファイルのパスなど）を、狭い幅では語の途中でも折り返す */
  breakAnywhere?: boolean;
}) {
  return (
    <td
      colSpan={colSpan}
      className={cn(
        "whitespace-nowrap px-3 py-1.5 align-middle text-md",
        align === "right" && "num text-right",
        align === "center" && "text-center",
        mono && "font-mono text-[12px]",
        nowrap && "whitespace-nowrap!",
        breakAnywhere && "wrap-anywhere",
        className,
      )}
    >
      {children}
    </td>
  );
}
