import { useRef, useState } from "react";

/**
 * いくつかの編集ダイアログのうち、開いている 1 つ（`current`。無ければ null）。ダイアログは開いている間だけ描き、
 * `props`（`open` と、閉じたら `current` を戻す `onOpenChange`）を渡す:
 *
 * ```tsx
 * const dialogs = useDialogs<"rename" | "remove">();
 * <DetailAction onClick={() => dialogs.show("rename")} … />
 * {dialogs.current === "rename" && <RenameDialog {...dialogs.props} … />}
 * ```
 */
export function useDialogs<K extends string>() {
  const [current, setCurrent] = useState<K | null>(null);
  // 開くたびに進める世代。送信完了で遅れて届いた古いダイアログの閉じる処理が、開き直した新しいダイアログを閉じないようにする
  const generation = useRef(0);
  const mine = generation.current;
  return {
    current,
    show: (kind: K) => {
      generation.current += 1;
      setCurrent(kind);
    },
    props: {
      open: true,
      onOpenChange: (open: boolean) => {
        if (!open && generation.current === mine) setCurrent(null);
      },
    },
  };
}
