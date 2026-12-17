import { useEffect } from "react";

/**
 * 幾何などを、替わったとき・外れたときに 1 つずつ dispose する。複数をまとめて 1 つの effect で捨てると、
 * 1 つが替わるたびに、生きている残りも捨てて GPU へ上げ直させてしまう（ホバーで輪郭だけが替わるたびに全部の辺、など）。
 */
export function useDispose(resource: { dispose: () => void }): void {
  useEffect(() => () => resource.dispose(), [resource]);
}
