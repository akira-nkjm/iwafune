import { keepPreviousData, type QueryKey, useQuery, useQueryClient } from "@tanstack/react-query";
import { useDebounced } from "@/lib/use-debounced";
import { type ApiError, api } from "./client";
import { keys } from "./keys";
import { currentRevision } from "./queries";
import type { CaseFromGeometryRequest, CommandText, Op, SetText } from "./types";

/** 入力を JSON の中身で比較し、最後の打鍵から待って Op の組み立てを問い合わせる。 */
function useDebouncedOpQuery<T>(
  request: object | null,
  delay: number,
  key: (revision: string | null, json: string) => QueryKey,
  load: (body: unknown) => Promise<T>,
  keepPrevious = false,
) {
  const revision = currentRevision(useQueryClient());
  const now = request === null ? "" : JSON.stringify(request);
  const json = useDebounced(now, delay);
  const query = useQuery<T, ApiError>({
    queryKey: key(revision, json),
    queryFn: () => load(JSON.parse(json)),
    enabled: json.length > 0,
    retry: false,
    staleTime: Number.POSITIVE_INFINITY,
    ...(keepPrevious ? { placeholderData: keepPreviousData } : {}),
  });
  const hasRequest = now.length > 0;
  const matchesRequest = json === now;
  const settled = matchesRequest && hasRequest && !(keepPrevious && query.isPlaceholderData);
  return { query, hasRequest, matchesRequest, settled };
}

/**
 * 打った引数を Op の列にするだけ（書き込まない。`POST /ops/from_command`）。
 * `ops` は今の引数の結果だけ。`latest` は待っている間も前の結果を出す（下書きの計算用）。
 */
export function useCommandOps(command: CommandText | null): {
  ops: Op[] | null;
  latest: Op[] | null;
  error: string | null;
} {
  const { query, hasRequest, settled } = useDebouncedOpQuery(
    command,
    250,
    (revision, json) => keys.commandOps(revision ?? "", json),
    (body) => api<Op[]>("/ops/from_command", { method: "POST", body }),
    true,
  );
  return {
    ops: settled ? (query.data ?? null) : null,
    latest: hasRequest ? (query.data ?? null) : null,
    error: settled ? (query.error?.message ?? null) : null,
  };
}

/** 打った文字列を Op にするだけ（書き込まない。`POST /ops/from_text`）。 */
export function useTextOp(text: SetText | null): { op: Op | null; error: string | null } {
  const { query, settled } = useDebouncedOpQuery(
    text,
    250,
    (revision, json) => keys.textOp(revision ?? "", json),
    (body) => api<Op>("/ops/from_text", { method: "POST", body }),
  );
  return {
    op: settled ? (query.data ?? null) : null,
    error: settled ? (query.error?.message ?? null) : null,
  };
}

/** 季節解析から新しいケースの Op を作る。保存とプレビューは既存の Op の入口を使う。 */
export function useEclipseCaseOp(id: string, at: string | null, mode: string) {
  const { query, matchesRequest, settled } = useDebouncedOpQuery(
    at && id.trim() ? { id, at, mode: mode || null } : null,
    500,
    keys.eclipseCaseOp,
    (body) => api<Op>("/ops/case_from_eclipse", { body }),
  );
  return {
    ops: settled && query.data ? [query.data] : null,
    error: matchesRequest ? query.error?.message : null,
  };
}

/** 最悪の日（太陽距離の最大・最小、地球距離の最大）からケースの Op の列を作る（書き込まない。`POST /ops/cases_from_geometry`）。 */
export function useGeometryCaseOps(request: CaseFromGeometryRequest | null) {
  const { query, settled } = useDebouncedOpQuery(request, 400, keys.geometryCaseOps, (body) =>
    api<Op[]>("/ops/cases_from_geometry", { method: "POST", body }),
  );
  return {
    ops: settled ? (query.data ?? null) : null,
    error: settled ? (query.error?.message ?? null) : null,
    pending: !settled || query.isFetching,
  };
}
