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

/** 保存待ちの位置。`unread` は、保存は済んだが設計を読み直せなかったときの、キャッシュに残った前の設計 */
export interface PendingPos {
  pos: ViewNodePos;
  unread?: DesignView;
}

/**
 * まだ描くのに使う保存待ちの位置。読み直した設計に同じ位置が入ったものと、保存が済んで、そのあと別の設計を
 * 読み直せたもの（位置が違えば、ほかの編集者が動かした）は外す
 */
export function unsettled(
  pending: ReadonlyMap<string, PendingPos>,
  stored: ReadonlyMap<string, ViewNodePos>,
  design: DesignView | undefined,
): Map<string, PendingPos> {
  return new Map(
    [...pending].filter(([id, { pos, unread }]) => {
      const now = stored.get(id);
      if (now && now.x === pos.x && now.y === pos.y) return false;
      return !unread || design === unread;
    }),
  );
}
