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

/** dry_run を 1 回送る */
function sendDryRun(ops: Op[], revision: string | null) {
  const body: ApplyRequest = { ops, base_revision: revision, dry_run: true };
  return api<ApplyResult>("/ops", { method: "POST", body });
}

/**
 * dry_run を送り、版ずれ（`revision_conflict`）で弾かれたら設計を読み直して 1 回だけ送り直す。
 * 外（CLI・別のタブ）で設計が進んだあとに開いたダイアログが、人の操作なしで確定できるようにする。
 * 読み直しても revision が進まない・また版ずれなら、そのまま弾かれた理由として返す（ループしない）。
 * `read`（ops を作るのに読んだ設計の revision）があれば、設計を読み直すだけで送り直さない（作り直すのは呼び手）。
 * 通ったら、進んだ revision のキーにも結果を入れておく（描き直しで revision が追いついても取り直さない）。
 */
async function dryRunRecovering(
  qc: QueryClient,
  ops: Op[],
  json: string,
  read?: string,
): Promise<ApplyResult> {
  const sent = read ?? currentRevision(qc);
  try {
    return await sendDryRun(ops, sent);
  } catch (e) {
    if (!(e as ApiError).revisionConflict) throw e;
    const now = await recovering(async () => {
      // 要るのは設計の revision だけ。画面の解析などの読み直しは始めるだけで、待たない
      await refreshDesignFirst(qc);
      return currentRevision(qc);
    });
    if (read !== undefined || now === null || now === sent) throw e;
    const result = await sendDryRun(ops, now);
    qc.setQueryData(keys.dryRun(now, json), result);
    return result;
  }
}

/** dry_run の問い合わせの設定（`useDryRun` と、hook を通さない検査が使う）。`applying` の間は問い合わせない */
export function dryRunOptions(qc: QueryClient, ops: Op[] | null, applying: boolean, read?: string) {
  const revision = read ?? currentRevision(qc);
  const json = ops && ops.length > 0 ? JSON.stringify(ops) : "";
  return queryOptions<ApplyResult, ApiError>({
    queryKey: keys.dryRun(revision ?? "", json),
    queryFn: () => dryRunRecovering(qc, ops ?? [], json, read),
    // 確定の最中は問い合わせない（確定で revision が進んだあとの、同じ Op の取り直しを避ける）
    enabled: json.length > 0 && !applying,
    retry: false,
    staleTime: Number.POSITIVE_INFINITY,
    // 編集のたびにキーが変わる。次の結果が来るまで前の結果を出しておき、プレビューが空に戻って跳ねないようにする
    placeholderData: keepPreviousData,
  });
}
