import type { DesignView, ViewNodePos } from "@/api/types";

/** 図の位置のスナップ（px） */
export const SNAP = 10;
export const snap = (v: number) => Math.round(v / SNAP) * SNAP;

/** 保存された図（GET /design の views）のうち、名前が `view` のもの。古いサーバーは views を返さないことがある */
export function savedView(design: DesignView | undefined, view: string) {
  return (design?.views ?? []).find((x) => x.id === view);
}

/** 保存された図の位置（GET /design の views。view/<view>.toml）。x, y は親に対する相対 */
export function savedLayout(design: DesignView, view: string): Map<string, ViewNodePos> {
  const out = new Map<string, ViewNodePos>();
  const v = savedView(design, view);
  if (!v) return out;
  for (const [id, n] of Object.entries(v.nodes))
    out.set(id, { id, x: n.x, y: n.y, w: n.w ?? null, h: n.h ?? null });
  return out;
}

/** 保存待ちの位置。`before` は動かしたときに読んであった保存済みの位置、`done` は保存できて設計を読み直したか */
export interface PendingPos {
  pos: ViewNodePos;
  before: ReadonlyMap<string, ViewNodePos>;
  done: boolean;
}

/**
 * まだ描くのに使う保存待ちの位置。読み直した設計に同じ位置が入ったものは外す。保存が済んだものは、読み直した
 * 設計の位置が違っても外す（読み直す前にほかの編集者が動かした。読み直しに失敗して設計が前のままなら残す）
 */
export function unsettled(
  pending: ReadonlyMap<string, PendingPos>,
  stored: ReadonlyMap<string, ViewNodePos>,
): Map<string, PendingPos> {
  return new Map(
    [...pending].filter(([id, { pos, before, done }]) => {
      const now = stored.get(id);
      if (now && now.x === pos.x && now.y === pos.y) return false;
      return !(done && stored !== before);
    }),
  );
}
