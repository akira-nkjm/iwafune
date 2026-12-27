import { useDryRun } from "@/api/ops";
import { useRecovering } from "@/api/recovery";
import type { Op } from "@/api/types";
import { useDebounced } from "@/lib/use-debounced";

/** 待った値（`debounced`）が今の ops と同じ中身か。違う間は確定できない（待っている古い値を検査した結果で確定しない） */
export function opsSettled(debounced: Op[] | null, ops: Op[] | null): boolean {
  return JSON.stringify(debounced) === JSON.stringify(ops);
}

/** 検査の状態から、確定してよいか。前の ops の結果を出している間（`placeholder`。オフラインで問い合わせが待ちのとき）は不可 */
export function opCheckOk(state: {
  ops: Op[] | null;
  settled: boolean;
  fetching: boolean;
  placeholder: boolean;
  hasData: boolean;
}): boolean {
  return (
    !!state.ops &&
    state.ops.length > 0 &&
    state.settled &&
    !state.fetching &&
    !state.placeholder &&
    state.hasData
  );
}

/**
 * Op を確定する前の検査。規則（ID の書き方・重複・時間割合の合計など）は持たず、POST /ops の dry_run に任せる。
 * 同じ ops の dry_run は 1 回だけ問い合わせる（OpPreview と同じクエリを共有する）。
 *
 * **dry_run の弾かれた理由の文（`previewError`）を出す場所は `OpPreview` だけ**（ダイアログの欄の下には出さない。同じ文が
 * 2 か所に出ていた）。欄の下に出すのは、サーバーに問い合わせる前に分かる入力の誤り（呼び手の `made.error`）だけ。
 * 欄の外枠を赤くしたいときは `failed` を使う。この規則は `ops/single-error.test.ts` が見張る。
 *
 * 版ずれ（外で設計が進んだ）は理由の文ではなく `revision` で伝える。設計を読み直すのは問い合わせの層
 * （`api/ops-preview.ts` の `dryRunOptions`）、進んだ revision で問い合わせ直すのは設計を購読する `useDryRun` なので、ここを使う画面はみな回復する。回復できなかったときは `reload` で人が押し直せる。
 * `read` は ops を作るのに読んだ設計の revision（確定にも同じものを渡すとき）。渡すと、その revision だけで検査する。
 */
export function useOpCheck(ops: Op[] | null, read?: string) {
  const debounced = useDebounced(ops, 250);
  const dry = useDryRun(debounced, read);
  const { refetch: recheck } = dry;
  const settled = opsSettled(debounced, ops);
  const recoveringNow = useRecovering();
  const stale = !!dry.error?.revisionConflict;
  const revision: "reloading" | "stale" | null =
    dry.isFetching && (recoveringNow || stale) ? "reloading" : stale ? "stale" : null;
  const diagnostics = dry.error?.diagnostics.filter((d) => d.severity === "error") ?? [];
  const previewError =
    dry.error && !stale
      ? diagnostics.length > 0
        ? diagnostics.map((d) => d.message).join(" / ")
        : dry.error.message
      : null;
  return {
    /** dry_run の結果（CLI・変わるファイル） */
    result: dry.data ?? null,
    /** dry_run が弾かれたか（理由の文は出さない。`previewError` は `OpPreview` だけが使う） */
    failed: !!dry.error,
    /** 弾かれた理由の文（`OpPreview` だけが表示する） */
    previewError,
    /** 外で設計が進んだ件: 読み直している間は `reloading`、回復できなかったときは `stale`（`reload` で読み直して問い合わせ直す） */
    revision,
    /** 設計を読み直して、dry_run を問い合わせ直す（`revision` が `stale` のときの「読み直す」ボタン） */
    reload: () => void recheck(),
    pending: !!ops && ops.length > 0 && (!settled || dry.isFetching),
    ok: opCheckOk({
      ops,
      settled,
      fetching: dry.isFetching,
      placeholder: dry.isPlaceholderData,
      hasData: !!dry.data,
    }),
  };
}
