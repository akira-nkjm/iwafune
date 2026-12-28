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

/** 手で決めた位置と大きさが同じか（どちらも決めていないときも同じ） */
export function samePos(a: ViewNodePos | undefined, b: ViewNodePos | undefined): boolean {
  if (!a || !b) return a === b;
  return (
    a.x === b.x && a.y === b.y && (a.w ?? null) === (b.w ?? null) && (a.h ?? null) === (b.h ?? null)
  );
}

/**
 * 位置と一緒に送る大きさ。ふつうは描いている大きさ `drawn` を送る。たたんだカード（`folded`。描いているのはカードの大きさ）と、
 * 送った大きさをまだ設計から読み直していないものは、読んだ設計の大きさ `stored`（手で決めていなければ無し）のままにする。
 * 読み直しに失敗している間に、ほかの人が元に戻した大きさを、書き戻さないように
 */
export function sizeToSend(
  drawn: { width?: number; height?: number },
  folded: boolean,
  stored: ViewNodePos | undefined,
  saved: ViewNodePos | undefined,
): Pick<ViewNodePos, "w" | "h"> {
  const [w, h] = [stored?.w ?? null, stored?.h ?? null];
  if (folded || (saved?.w ?? null) !== w || (saved?.h ?? null) !== h) return { w, h };
  return { w: drawn.width ? snap(drawn.width) : null, h: drawn.height ? snap(drawn.height) : null };
}

/** 送った編集。保存の最中（返事を待っている間）は `saving` */
export interface Sent {
  saving: boolean;
}

/**
 * 送った編集 `mine` が終わったあとの一覧。設計が変わらずに終わったら（弾かれた・いまの設計と同じだった）外し、変わったら
 * 保存の最中でなくして残す（新しい設計が届くまで描く。読み直しに失敗しても、次の編集を止めない）
 */
export function finished<T extends Sent>(sent: readonly T[], mine: T, changed: boolean): T[] {
  return sent.flatMap((x) => (x !== mine ? [x] : changed ? [{ ...x, saving: false }] : []));
}

/** 送った移動。設計を読み直して保存した位置が入るまで、こちらの位置を描く */
export interface SentMove extends Sent {
  /** 動かしたときに描いていた設計の revision */
  revision: string;
  nodes: readonly ViewNodePos[];
}

/**
 * まだ描くのに使う移動: 描いている設計から動かしたもの（送った順）。設計の revision が変わったら、もう使わない。
 * 保存できた移動は新しい設計に入っていて、入っていない移動は revision が古いので弾かれるため
 */
export function currentMoves(
  moves: readonly SentMove[],
  revision: string | undefined,
): readonly SentMove[] {
  const left = moves.filter((m) => m.revision === revision);
  return left.length === moves.length ? moves : left;
}

/**
 * 描く位置: 保存された位置に、まだ使う移動を送った順に重ねる。重ねる移動が無ければ `stored` をそのまま返す。
 * 新しい Map を返すと、済んだ移動の後始末だけでノードを置き直し、その間に選んだ枠の選択が外れるため
 */
export function withMoves(
  stored: ReadonlyMap<string, ViewNodePos>,
  moves: readonly SentMove[],
  revision: string | undefined,
): ReadonlyMap<string, ViewNodePos> {
  const rows = currentMoves(moves, revision).flatMap((m) => m.nodes);
  if (rows.length === 0) return stored;
  return new Map([...stored, ...rows.map((n) => [n.id, n] as const)]);
}
