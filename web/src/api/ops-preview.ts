import {
  keepPreviousData,
  type QueryClient,
  queryOptions,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { type ApiError, api } from "./client";
import { keys } from "./keys";
import { useApplying } from "./ops-apply";
import { currentRevision, useDesign } from "./queries";
import { recovering } from "./recovery";
import { refreshDesignFirst } from "./refresh";
import type { ApplyRequest, ApplyResult, Op } from "./types";

/**
 * 書き込まずに Op を試す（dry_run）。確定前に「CLI としてコピー」と変わるファイルを見せるのに使う。
 * ops が空なら問い合わせない。設計の読み直しで revision が進んだら、新しい revision で問い合わせ直す（設計を購読して描き直す）。
 * `read` は ops を作るのに読んだ設計の revision。渡すと、いつもその revision で試す（`OpsRequest.revision` と揃える）。
 */
export function useDryRun(ops: Op[] | null, read?: string) {
  const qc = useQueryClient();
  useDesign();
  return useQuery(dryRunOptions(qc, ops, useApplying(), read));
}

/**
 * `revision` を元に dry_run を 1 回送る。版ずれ（`revision_conflict`）で弾かれたら、設計を読み直してから、弾かれた理由を返す。
 * **ここでは送り直さない。** 問い合わせ直すのは設計を購読している側（`useDryRun`）で、読み直しで revision が進めばキーが
 * 変わり、新しい revision の問い合わせが 1 つだけ始まる。だから、キーの revision と送った revision はいつも同じで、
 * 確定の最中（`applying`）に回復が重なっても、余分な dry_run は飛ばない。
 * 外（CLI・別のタブ）で設計が進んだあとに開いたダイアログも、これで人の操作なしに確定できる。
 * `read`（ops を作るのに読んだ設計の revision）を渡した問い合わせは、キーがいつもその revision なので、読み直しても問い合わせ直さない
 * （作り直すのは呼び手）。
 * 読み直しても revision が進まなければキーは変わらないので、弾かれた理由が残る（ループしない）。
 */
async function sendDryRun(
  qc: QueryClient,
  ops: Op[],
  revision: string | null,
): Promise<ApplyResult> {
  const body: ApplyRequest = { ops, base_revision: revision, dry_run: true };
  try {
    return await api<ApplyResult>("/ops", { method: "POST", body });
  } catch (e) {
    // 要るのは設計の revision だけ。画面の解析などの読み直しは始めるだけで、待たない
    if ((e as ApiError).revisionConflict) await recovering(() => refreshDesignFirst(qc));
    throw e;
  }
}

/** dry_run の問い合わせの設定（`useDryRun` と、hook を通さない検査が使う）。`applying` の間は問い合わせない */
export function dryRunOptions(qc: QueryClient, ops: Op[] | null, applying: boolean, read?: string) {
  const revision = read ?? currentRevision(qc);
  const json = ops && ops.length > 0 ? JSON.stringify(ops) : "";
  return queryOptions<ApplyResult, ApiError>({
    queryKey: keys.dryRun(revision ?? "", json),
    queryFn: () => sendDryRun(qc, ops ?? [], revision),
    // 確定の最中は問い合わせない（確定で revision が進んだあとの、同じ Op の取り直しを避ける）
    enabled: json.length > 0 && !applying,
    retry: false,
    staleTime: Number.POSITIVE_INFINITY,
    // 編集のたびにキーが変わる。次の結果が来るまで前の結果を出しておき、プレビューが空に戻って跳ねないようにする
    placeholderData: keepPreviousData,
  });
}
