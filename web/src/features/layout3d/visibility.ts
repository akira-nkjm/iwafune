import type { FocusRequest } from "@/kit/scene3d/types";

export type { FocusRequest };

/**
 * 配置のページの表示・非表示（ページの中だけの状態。設計データには書かない）。
 * 部品は ID の集合で隠し、座標の表示（原点の軸・地面の格子・画面隅の軸）は 1 つずつ切り替える。
 */

/** 部品の組（フォルダーの子孫など）の表示の状態。一部だけ隠れていれば `mixed` */
export type Visibility = "shown" | "hidden" | "mixed";

/** 隠した ID の集合に対する、部品の組の表示の状態（組が空なら `shown`） */
export function visibilityOf(hidden: ReadonlySet<string>, ids: readonly string[]): Visibility {
  const n = ids.filter((id) => hidden.has(id)).length;
  return n === 0 ? "shown" : n === ids.length ? "hidden" : "mixed";
}

/** 目のアイコンを押したときの次の集合: すべて隠れていれば出し、1 つでも見えていればまとめて隠す */
export function toggleHidden(hidden: ReadonlySet<string>, ids: readonly string[]): Set<string> {
  const next = new Set(hidden);
  const show = visibilityOf(hidden, ids) === "hidden";
  for (const id of ids) {
    if (show) next.delete(id);
    else next.add(id);
  }
  return next;
}

/** 補助の表示の種類（視野の円錐・噴流の円錐・原点の軸・地面の格子・画面隅の軸・太陽の矢印・枠線だけの表示・形状ファイル）。太陽の矢印は太陽方向を渡したときだけ出す（`sunHelper`） */
export const SCENE_HELPERS = [
  "fov",
  "plume",
  "origin",
  "grid",
  "gizmo",
  "sun",
  "wireframe",
  "shapes",
] as const;
export type SceneHelper = (typeof SCENE_HELPERS)[number];
/** 円錐の表示の種類 */
export type ConeHelper = Extract<SceneHelper, "fov" | "plume">;
export type SceneHelpers = Record<SceneHelper, boolean>;

/** 既定では視野と噴流と画面隅の軸だけ出す（原点の軸と地面の格子は、必要なときに出す） */
export const DEFAULT_SCENE_HELPERS: SceneHelpers = {
  fov: true,
  plume: true,
  origin: false,
  grid: false,
  gizmo: true,
  sun: false,
  // 枠線だけの表示（すべての部品の面をほぼ透明にして、中の配置を見通す）は、押したときだけ
  wireframe: false,
  // 形状ファイルのある部品は、箱の代わりにその形で描く
  shapes: true,
};

/**
 * 熱の画像の既定: 視野と噴流の円錐は温度の色に重なって読みにくいので、最初は出さない（ボタンで出せる）。
 * 太陽の矢印は、太陽方向を渡したとき（非定常）に最初から出す。
 */
export const HEAT_SCENE_HELPERS: SceneHelpers = {
  ...DEFAULT_SCENE_HELPERS,
  fov: false,
  plume: false,
  sun: true,
};

/** 切り替えのボタンに出す補助の種類: 太陽の矢印は太陽方向があるとき、形状は形状ファイルを持つ部品があるときだけ */
export function visibleHelpers(hasSun: boolean, hasShapes = false): readonly SceneHelper[] {
  return SCENE_HELPERS.filter((k) => (k !== "sun" || hasSun) && (k !== "shapes" || hasShapes));
}

/** 組（`ids`）だけが見えていて、ほかの描ける部品（`placed` の残り）がすべて隠れているか */
export function isIsolated(
  hidden: ReadonlySet<string>,
  placed: readonly string[],
  ids: readonly string[],
): boolean {
  const keep = new Set(ids);
  const others = placed.filter((id) => !keep.has(id));
  return (
    others.length > 0 && others.every((id) => hidden.has(id)) && ids.every((id) => !hidden.has(id))
  );
}

/** 「この部品だけ表示」の次の隠す集合: 組だけが見えていればすべて表示に戻し、そうでなければ組の外の描ける部品を隠す */
export function isolate(
  hidden: ReadonlySet<string>,
  placed: readonly string[],
  ids: readonly string[],
): Set<string> {
  if (isIsolated(hidden, placed, ids)) return new Set();
  const keep = new Set(ids);
  return new Set(placed.filter((id) => !keep.has(id)));
}
