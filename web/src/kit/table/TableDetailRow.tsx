import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/** 詳細の幅を親の表の列幅の計算から外し、内側でスクロールさせる。 */
export function TableDetailRow({
  colSpan,
  children,
  id,
  className,
}: {
  colSpan: number;
  children: ReactNode;
  id?: string;
  className?: string;
}) {
  return (
    <tr id={id}>
      <td colSpan={colSpan} className={cn("px-3 py-2", className)}>
        <div className="overflow-auto [contain:inline-size]">{children}</div>
      </td>
    </tr>
  );
}
