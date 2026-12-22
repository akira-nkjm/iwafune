import { type PointerEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { useT } from "@/i18n";
import {
  clampTreeWidth,
  DETAIL_WIDTH,
  maxPaneWidth,
  type PaneWidth,
  paneColumns,
  readTreeWidth,
  TREE_WIDTH,
  writeTreeWidth,
} from "./tree-width";

/** 幅を決める欄の幅と、境目のつまみの操作。`sign` は右へ動かしたときに幅が増えるなら 1、減るなら -1 */
function usePaneWidth(spec: PaneWidth, sign: 1 | -1, fixed: "list" | "detail") {
  const [saved, setWidth] = useState<number>(spec.initial);
  const container = useRef<HTMLDivElement>(null);
  const [containerWidth, setContainerWidth] = useState(0);
  useEffect(() => {
    const el = container.current;
    if (!el) return;
    setContainerWidth(el.clientWidth);
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => setContainerWidth(el.clientWidth));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  // 上限が無い欄は、ウィンドウを狭めたときに保存値がはみ出さないよう表示時にも収める（保存値は変えない）
  const limit = maxPaneWidth(spec, fixed, containerWidth);
  const width = Math.min(saved, limit);
  const drag = useRef<{ x: number; width: number } | null>(null);
  useEffect(() => setWidth(readTreeWidth(undefined, spec)), [spec]);
  const update = (next: number, save = false) => {
    const value = Math.min(clampTreeWidth(next, spec), limit);
    setWidth(value);
    if (save) writeTreeWidth(value, undefined, spec);
  };
  const dragged = (event: PointerEvent, from: { x: number; width: number }) =>
    from.width + sign * (event.clientX - from.x);
  const move = (event: PointerEvent) => {
    if (drag.current) update(dragged(event, drag.current));
  };
  const finish = (event: PointerEvent) => {
    if (!drag.current) return;
    // つまみを動かしていないクリックでは、表示上限で収めた幅を保存値として確定しない
    if (event.clientX !== drag.current.x) update(dragged(event, drag.current), true);
    drag.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId))
      event.currentTarget.releasePointerCapture(event.pointerId);
  };
  return {
    width,
    limit,
    container,
    separator: {
      onPointerDown: (event: PointerEvent) => {
        if (event.button !== 0) return;
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { x: event.clientX, width };
      },
      onPointerMove: move,
      onPointerUp: finish,
      onPointerCancel: () => {
        drag.current = null;
        writeTreeWidth(saved, undefined, spec);
      },
      onLostPointerCapture: () => {
        drag.current = null;
      },
      onKeyDown: (event: React.KeyboardEvent) => {
        const widths: Record<string, number> = {
          ArrowLeft: width - sign * 10,
          ArrowRight: width + sign * 10,
          Home: spec.min,
          End: limit,
        };
        const next = widths[event.key];
        if (next === undefined) return;
        event.preventDefault();
        update(next, true);
      },
    },
  };
}

/**
 * 一覧と詳細を左右に並べ、境目のつまみ（ドラッグとキーボード）で幅を変える。`fixed` は幅を決める欄で、
 * `list`（既定。ツリー）は一覧の列幅、`detail`（カードの一覧）は詳細の欄の幅を決め、もう一方が残りを使う。
 * `detail` で詳細が無いときは一覧だけを全幅に出す（一覧の要素はそのままなので、選んでもスクロールが戻らない）。
 */
export function TreePane({
  list,
  detail,
  fixed = "list",
}: {
  list: ReactNode;
  detail: ReactNode;
  fixed?: "list" | "detail";
}) {
  const t = useT().common;
  const spec = fixed === "list" ? TREE_WIDTH : DETAIL_WIDTH;
  const { width, limit, container, separator } = usePaneWidth(
    spec,
    fixed === "list" ? 1 : -1,
    fixed,
  );
  const alone = fixed === "detail" && !detail;
  const columns = paneColumns(fixed, width, alone);
  return (
    <div
      ref={container}
      className="grid min-h-0 flex-1 overflow-x-auto border-line border-t"
      style={{ gridTemplateColumns: columns }}
    >
      <div className="min-h-0 min-w-0 overflow-hidden">{list}</div>
      {!alone && (
        <>
          {/* biome-ignore lint/a11y/useSemanticElements: 操作可能な縦のウィンドウ分割バー（静的な hr ではない） */}
          <div
            {...separator}
            role="separator"
            tabIndex={0}
            aria-label={t.resizeTree}
            aria-orientation="vertical"
            aria-valuemin={spec.min}
            aria-valuemax={limit}
            aria-valuenow={width}
            className="touch-none cursor-col-resize border-line border-x bg-panel-2 hover:bg-accent-tint focus-visible:bg-accent-tint focus-visible:outline-2 focus-visible:outline-accent"
          />
          <aside className="flex min-h-0 min-w-0 flex-col overflow-hidden [&>div]:flex-1">
            {detail}
          </aside>
        </>
      )}
    </div>
  );
}
