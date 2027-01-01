import { type PointerEvent, useEffect, useMemo, useRef, useState } from "react";
import { createWheelClassifier, wheelPixels, zoomFactor } from "@/lib/wheel-input";
import {
  boundsKey,
  fitView,
  metresPerPixel,
  type PlaneView,
  type PlotSize,
  panned,
  windowOf,
  zoomedAbout,
} from "./plane-window";
import type { Bounds, Pt } from "./rotating-model";

/** 描いた区画（軸の余白を除く長方形）の、SVG の中での位置と大きさ（SVG の座標は画面の px と一致する） */
export interface PlotBox extends PlotSize {
  left: number;
  top: number;
}

/**
 * 平面の図の窓の操作: ドラッグで移動、ピンチと Ctrl / ⌘ + ホイールでカーソルの位置を中心に拡大・縮小、スクロールで移動
 * （読み方は図と 3D と共通の `lib/wheel-input`、割り当てはブロック図と同じ）。
 * 動かすまでは `bounds`（軌跡の範囲）に合わせた窓で、`bounds` の値が変わったら（描く区間や窓の決め方を替えたら）合わせた窓に戻る。
 */
export function usePlaneWindow(bounds: Bounds, box: PlotBox) {
  const svg = useRef<SVGSVGElement>(null);
  const key = boundsKey(bounds);
  const [moved, setMoved] = useState<PlaneView | null>(null);
  // 合わせた窓の値が変わったら、動かした窓は捨てる（値が元に戻ったときに、前の拡大がよみがえらないように）
  const [seenKey, setSeenKey] = useState(key);
  if (seenKey !== key) {
    setSeenKey(key);
    setMoved(null);
  }
  const shown = moved ?? fitView(bounds);
  // 時刻だけが進んだときは同じ窓を返す（`shown` と `box` は描くたびに作り直されるので、参照でなく値で比べる。
  // 窓が変わると、`EquiPlane` は軌跡の全部の点を写し直す）
  const { cx, cy, zoom } = shown;
  const { hx, hy } = bounds;
  const { width, height } = box;
  const w = useMemo(
    () => windowOf({ cx, cy, zoom }, { hx, hy }, { width, height }),
    [cx, cy, zoom, hx, hy, width, height],
  );
  const grab = useRef<{ id: number; x: number; y: number } | null>(null);

  /** 続けて届いた操作が前の操作の上に重なるよう、いつも最新の見方から次を作る */
  const change = (next: (v: PlaneView) => PlaneView) =>
    setMoved((old) => next(old ?? fitView(bounds)));

  /** 画面の px だけ中身を動かす（右・下が正。つかんだ点が指についてくる） */
  const drag = (dx: number, dy: number) =>
    change((v) => {
      const k = metresPerPixel(bounds, box, v.zoom);
      return panned(v, -dx * k, dy * k);
    });
  /** 画面の点の、図の座標 */
  const pointAt = (v: PlaneView, clientX: number, clientY: number): Pt => {
    const r = svg.current?.getBoundingClientRect();
    if (!r) return [v.cx, v.cy];
    const k = metresPerPixel(bounds, box, v.zoom);
    return [
      v.cx + (clientX - r.left - box.left - box.width / 2) * k,
      v.cy - (clientY - r.top - box.top - box.height / 2) * k,
    ];
  };

  const onWheel = useRef((_: WheelEvent) => {});
  const [classify] = useState(createWheelClassifier);
  useEffect(() => {
    onWheel.current = (e) => {
      e.preventDefault();
      const kind = classify(e, e.timeStamp);
      if (kind === "pinch" || (kind === "notch" && (e.ctrlKey || e.metaKey))) {
        const factor = zoomFactor(kind, e.deltaY);
        const { clientX, clientY } = e;
        change((v) => zoomedAbout(v, pointAt(v, clientX, clientY), factor));
        return;
      }
      const d = wheelPixels(e, box.height);
      // Shift 付きの縦の量は左右の移動（横の量で届くブラウザではそのまま）
      if (e.shiftKey && d.x === 0) drag(-d.y, 0);
      else drag(-d.x, -d.y);
    };
  });
  useEffect(() => {
    const el = svg.current;
    if (!el) return;
    // React の onWheel は passive で、ページのスクロールとブラウザの拡大を止められない
    const listen = (e: WheelEvent) => onWheel.current(e);
    el.addEventListener("wheel", listen, { passive: false });
    return () => el.removeEventListener("wheel", listen);
  }, []);

  const release = (e: PointerEvent) => {
    if (grab.current?.id === e.pointerId) grab.current = null;
  };
  return {
    svg,
    window: w,
    /** 合わせた窓から動かしてあるか */
    moved: moved !== null,
    zoomBy: (factor: number) => change((v) => zoomedAbout(v, [v.cx, v.cy], factor)),
    home: () => setMoved(null),
    handlers: {
      onPointerDown: (e: PointerEvent<SVGSVGElement>) => {
        // 左ボタン（指）と中ボタン。右ボタンはブラウザのメニューのまま
        if (grab.current || (e.button !== 0 && e.button !== 1)) return;
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        grab.current = { id: e.pointerId, x: e.clientX, y: e.clientY };
      },
      onPointerMove: (e: PointerEvent<SVGSVGElement>) => {
        const g = grab.current;
        if (g?.id !== e.pointerId) return;
        drag(e.clientX - g.x, e.clientY - g.y);
        grab.current = { id: g.id, x: e.clientX, y: e.clientY };
      },
      onPointerUp: release,
      onPointerCancel: release,
    },
  };
}
