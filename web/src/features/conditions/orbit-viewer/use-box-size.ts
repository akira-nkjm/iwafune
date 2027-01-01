import { useLayoutEffect, useRef, useState } from "react";
import type { PlotSize } from "./plane-window";

/**
 * 図の置き場所の大きさ [px]（変わるたびに更新する）。SVG の座標を画面の px に一致させ、文字と記号の大きさを
 * 置き場所の大きさによらず一定にするのに使う。測る前（とブラウザの外）は `initial`。
 */
export function useBoxSize<E extends HTMLElement>(initial: PlotSize) {
  const ref = useRef<E>(null);
  const [size, setSize] = useState(initial);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => {
      // 端数は切り捨てる（切り上げると、図の端が置き場所からはみ出す）
      const box = el.getBoundingClientRect();
      const [width, height] = [Math.floor(box.width), Math.floor(box.height)];
      // 隠れている間（大きさ 0）は、前の大きさのまま
      if (width > 0 && height > 0)
        setSize((old) => (old.width === width && old.height === height ? old : { width, height }));
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  return { ref, size };
}
