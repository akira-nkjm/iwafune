import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/** 整形済みの値と単位を、改行されないひとまとまりとして出す。 */
export function QuantityText({ children, className }: { children: ReactNode; className?: string }) {
  return <span className={cn("num whitespace-nowrap", className)}>{children}</span>;
}
