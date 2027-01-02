/** 図の縮尺をどのフェーズに合わせるか（DOM・three.js を使わない純粋な関数）。 */

/** 合わせ方: 時刻を動かすフェーズ、または描くフェーズのすべて */
export type Fit = "current" | "all";

/** 図に収める層。選んだフェーズに合わせるときは、控えめに描く層（`muted`）を除く。除くと何も残らなければ全部 */
export function fittedLayers<L extends { muted: boolean }>(
  layers: readonly L[],
  fit: Fit,
): readonly L[] {
  if (fit === "all") return layers;
  const chosen = layers.filter((l) => !l.muted);
  return chosen.length > 0 ? chosen : layers;
}

/** 合わせる相手の印（変わったら、3D の視点を合わせ直す） */
export function fitKey(fit: Fit, current: number | null, enabled: readonly number[]): string {
  return fit === "all" || current === null ? `all:${enabled.join(",")}` : `${current}`;
}
