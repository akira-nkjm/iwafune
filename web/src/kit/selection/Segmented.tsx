import { cn } from "@/lib/cn";

/** ラジオグループの矢印キーで次に選ぶ位置（対象外のキーは null）。端では反対の端へ回る */
export function segmentedStep(count: number, index: number, key: string): number | null {
  switch (key) {
    case "ArrowRight":
    case "ArrowDown":
      return (index + 1) % count;
    case "ArrowLeft":
    case "ArrowUp":
      return (index - 1 + count) % count;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}

/** 2〜5 個の選択肢の切り替え（溝の上に選ばれた面が浮く） */
export function Segmented<T extends string>({
  options,
  value,
  onChange,
  size = "md",
  className,
  label,
}: {
  options: readonly { value: T; label: string }[];
  value: T | null;
  onChange: (v: T) => void;
  size?: "sm" | "md";
  className?: string;
  label: string;
}) {
  const stop = options.some((o) => o.value === value) ? value : options[0]?.value;
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className={cn("inline-flex rounded-control border border-line bg-sunken p-0.5", className)}
    >
      {options.map((o, index) => (
        // biome-ignore lint/a11y/useSemanticElements: 見た目を揃えたボタン型のラジオ
        <button
          type="button"
          role="radio"
          aria-checked={o.value === value}
          key={o.value}
          // 矢印キーで動くラジオグループ。Tab で止まるのは選ばれた 1 つ（選ばれていなければ最初）だけ
          tabIndex={o.value === stop ? 0 : -1}
          onClick={() => onChange(o.value)}
          onKeyDown={(event) => {
            const next = segmentedStep(options.length, index, event.key);
            const target = next === null ? undefined : options[next];
            if (!target) return;
            event.preventDefault();
            onChange(target.value);
            const buttons =
              event.currentTarget.parentElement?.querySelectorAll<HTMLElement>('[role="radio"]');
            buttons?.[next ?? 0]?.focus();
          }}
          className={cn(
            "rounded-[8px] font-medium text-ink-3 transition-colors hover:text-ink",
            size === "sm" ? "h-6 px-2 text-2xs" : "h-7 px-2.5 text-xs",
            o.value === value && "bg-panel text-ink shadow-panel ring-1 ring-line",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}
