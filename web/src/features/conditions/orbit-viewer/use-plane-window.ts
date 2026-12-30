import { type PointerEvent, useEffect, useRef, useState } from "react";
import { createWheelClassifier, wheelPixels, zoomFactor } from "@/lib/wheel-input";
import { panned, windowKey, zoomedAbout } from "./plane-window";
import type { Pt, Window } from "./rotating-model";

/** 描いた区画（軸の余白を除く正方形）の、SVG の座標での位置と大きさ */
export interface PlotBox {
  left: number;
  top: number;
  size: number;
  /** SVG の `viewBox` の幅（画面の px との比を決める） */
  viewWidth: number;
}

/**
 * 平面の図の窓の操作: ドラッグで移動、ピンチと Ctrl / ⌘ + ホイールでカーソルの位置を中心に拡大・縮小、スクロールで移動
 * （読み方は図と 3D と共通の `lib/wheel-input`、割り当てはブロック図と同じ）。
 * 動かすまでは `fit`（軌跡に合わせた窓）で、`fit` の値が変わったら（描く区間や窓の決め方を替えたら）合わせた窓に戻る。
 */
export function usePlaneWindow(fit: Window, box: PlotBox) {
  const svg = useRef<SVGSVGElement>(null);
  const key = windowKey(fit);
  const [moved, setMoved] = useState<Window | null>(null);
  // 合わせた窓の値が変わったら、動かした窓は捨てる（値が元に戻ったときに、前の拡大がよみがえらないように）
  const [seenKey, setSeenKey] = useState(key);
  if (seenKey !== key) {
    setSeenKey(key);
    setMoved(null);
  }
  const shown = moved ?? fit;
  const grab = useRef<{ id: number; x: number; y: number } | null>(null);

  /** 続けて届いた操作が前の操作の上に重なるよう、いつも最新の窓から次を作る */
  const change = (next: (w: Window) => Window) => setMoved((old) => next(old ?? fit));

  /** 画面の 1 px の、図の座標 [m] での長さ（窓 `w` のとき） */
  const metresPerPixel = (w: Window) => {
    const width = svg.current?.getBoundingClientRect().width || box.viewWidth;
    return ((box.viewWidth / width) * 2 * w.half) / box.size;
  };
  /** 画面の px だけ中身を動かす（右・下が正。つかんだ点が指についてくる） */
  const drag = (dx: number, dy: number) =>
    change((w) => {
      const k = metresPerPixel(w);
      return panned(w, -dx * k, dy * k);
    });
  /** 画面の点の、図の座標 */
  const pointAt = (w: Window, clientX: number, clientY: number): Pt => {
    const r = svg.current?.getBoundingClientRect();
    if (!r?.width) return [w.cx, w.cy];
    const k = box.viewWidth / r.width;
    const u = ((clientX - r.left) * k - box.left) / box.size;
    const v = ((clientY - r.top) * k - box.top) / box.size;
    return [w.cx + (2 * u - 1) * w.half, w.cy + (1 - 2 * v) * w.half];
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
        change((w) => zoomedAbout(w, fit, pointAt(w, clientX, clientY), factor));
        return;
      }
      const d = wheelPixels(e, svg.current?.clientHeight ?? box.size);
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
    window: shown,
    /** 合わせた窓から動かしてあるか */
    moved: shown !== fit,
    zoomBy: (factor: number) => change((w) => zoomedAbout(w, fit, [w.cx, w.cy], factor)),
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
