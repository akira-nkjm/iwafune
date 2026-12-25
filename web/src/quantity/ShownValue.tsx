import type { ValueView } from "@/api/types";
import { valueText } from "./format";

/** 表示だけの値（ホバーで直し方を出す） */
export function ShownValue({ value, reason }: { value: ValueView | undefined; reason: string }) {
  return (
    <span className="block truncate font-mono text-[12px]" title={`${valueText(value)}\n${reason}`}>
      {valueText(value)}
    </span>
  );
}
