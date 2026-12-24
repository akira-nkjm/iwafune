/** 分割した欄の幅の範囲と保存先（CSS px）。物理量ではなく画面の配置だけ。 */
export interface PaneWidth {
  readonly key: string;
  readonly min: number;
  readonly max: number;
  readonly initial: number;
}

/** ツリーの一覧の列幅（ツリーの表示。詳細は残りの幅） */
export const TREE_WIDTH: PaneWidth = {
  key: "iwafune.tree.width",
  min: 320,
  max: 380,
  initial: 350,
};
/**
 * 詳細の欄の幅（一覧の表示。カードの並びが残りの幅を使う）。上限は持たず、コンテナ幅から
 * 一覧の最小幅を引いた分まで広げられる（`maxPaneWidth`）。
 */
export const DETAIL_WIDTH: PaneWidth = {
  key: "iwafune.detail.width",
  min: 440,
  max: Number.POSITIVE_INFINITY,
  initial: 560,
};
/**
 * 欄ごとの、残りの幅を使うときの最小の幅 [px]。キーは**その欄**（`list` は一覧、`detail` は詳細）。幅を決める欄の隣は
 * 残りの幅を使うので、幅を決める欄が一覧なら `detail` の値を詳細に、詳細なら `list` の値を一覧に使う。
 * コンテンツ幅が足りないときは、潰さずに欄の列を横にスクロールさせる
 */
export const REST_MIN = { list: 280, detail: 320 } as const;

/**
 * 一覧と詳細の 3 列（欄・つまみ 6px・欄）の `grid-template-columns`。`fixed` は幅を決める欄。
 * `alone` は一覧だけを全幅に出す（詳細が無いとき）。`TreePane` と読み込み中の骨組みが同じ列にそろえる。
 */
export function paneColumns(fixed: "list" | "detail", width: number, alone = false): string {
  if (alone) return "minmax(0, 1fr)";
  return fixed === "list"
    ? `${width}px 6px minmax(${REST_MIN.detail}px, 1fr)`
    : `minmax(${REST_MIN.list}px, 1fr) 6px ${width}px`;
}

/** 境目のつまみの幅 [px]（`paneColumns` の 6px と同じ） */
export const SEPARATOR_WIDTH = 6;

/**
 * 実際に広げられる上限 [px]。`spec.max` が有限ならそのまま、無限なら（コンテナ幅 − 隣の欄の最小幅 − つまみ）。
 * コンテナ幅が分からない間（未測定）は `spec.min` を下回らない範囲で `spec.initial` を使う。
 */
export function maxPaneWidth(
  spec: PaneWidth,
  fixed: "list" | "detail",
  containerWidth: number,
): number {
  if (Number.isFinite(spec.max)) return spec.max;
  if (!(containerWidth > 0)) return Math.max(spec.min, spec.initial);
  const rest = fixed === "list" ? REST_MIN.detail : REST_MIN.list;
  return Math.max(spec.min, containerWidth - rest - SEPARATOR_WIDTH);
}

type WidthStorage = Pick<Storage, "getItem" | "setItem">;
type GetStorage = () => WidthStorage;
const browserStorage: GetStorage = () => window.localStorage;

/** 保存値とドラッグ位置を同じ範囲に収める。 */
export function clampTreeWidth(width: number, spec: PaneWidth = TREE_WIDTH): number {
  return Number.isFinite(width) ? Math.max(spec.min, Math.min(spec.max, width)) : spec.initial;
}

/** SSR・ストレージ拒否・不正な保存値でも既定幅で表示できる。 */
export function readTreeWidth(
  getStorage: GetStorage = browserStorage,
  spec: PaneWidth = TREE_WIDTH,
): number {
  try {
    const value = getStorage().getItem(spec.key);
    return value?.trim() ? clampTreeWidth(Number(value), spec) : spec.initial;
  } catch {
    return spec.initial;
  }
}

/** 保存できなくても幅の変更は使える。 */
export function writeTreeWidth(
  width: number,
  getStorage: GetStorage = browserStorage,
  spec: PaneWidth = TREE_WIDTH,
): void {
  try {
    getStorage().setItem(spec.key, String(clampTreeWidth(width, spec)));
  } catch {
    // ストレージを無効にした環境では、この画面を開いている間だけ保持する。
  }
}
