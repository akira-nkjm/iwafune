import { useQuery } from "@tanstack/react-query";
import { formatKey, formatQuantity } from "./format-batch";

/**
 * 値が変わった直後に出し続ける前の文字列。単位（次元・単位）が同じときだけ使う
 * （違う単位の文字列を新しい値として出さない）。`previousKey` は前の問い合わせのキー（`formatKey`）
 */
export function keptWhileSameUnit(
  previous: string | undefined,
  previousKey: readonly unknown[] | undefined,
  item: { dimension: string; unit: string | null },
): string | undefined {
  if (!previousKey || previousKey[1] !== item.dimension || previousKey[2] !== item.unit)
    return undefined;
  return previous;
}

/**
 * SI の値の表示文字列（例: 0.0182 W → "18.2 mW"）。単位と桁は Rust（sat_units::format）が選ぶ。
 * unit を渡すとその単位で（比を "%" で出すなど）。届くまでと失敗したときは null。
 * 同じ単位のまま値が変わったとき（再生で刻々と変わる温度など）は、新しい文字列が届くまで前の文字列を出し続ける（待ちの印に戻さない。表示が点滅しないように）。
 * 次元や単位が変わったときは前の文字列を出さず null（呼び手の fallback）に戻す。
 */
export function useFormatted(
  si: number | null | undefined,
  dimension: string | null | undefined,
  unit: string | null = null,
): string | null {
  const enabled = typeof si === "number" && Number.isFinite(si) && !!dimension;
  const item = { si: enabled ? (si as number) : 0, dimension: dimension ?? "", unit };
  const q = useQuery({
    queryKey: formatKey(item),
    queryFn: () => formatQuantity(item),
    enabled,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 10 * 60_000,
    retry: false,
    placeholderData: (previous, previousQuery) =>
      keptWhileSameUnit(previous, previousQuery?.queryKey, item),
  });
  // 値が無いときの問い合わせのキーは「0」と同じなので、ほかの値 0 の結果を使い回さないようにする
  return enabled ? (q.data ?? null) : null;
}
