import { House, ZoomIn, ZoomOut } from "lucide-react";
import { memo, type ReactNode, useId } from "react";
import { useT } from "@/i18n";
import { ViewHelp } from "@/kit/view/ViewHelp";
import { ViewButton, ViewCorner, ViewToolbar } from "@/kit/view/ViewToolbar";
import { type Tone, toneVar, uiVar } from "@/lib/tone";
import { NOTCH_ZOOM_STEP } from "@/lib/wheel-input";
import { useFormatted } from "@/quantity/use-formatted";
import { inWindow, type PlotSize } from "./plane-window";
import { type Bounds, edgeArrow, niceTicks, type Pt, type Window } from "./rotating-model";
import { useBoxSize } from "./use-box-size";
import { usePlaneWindow } from "./use-plane-window";
import { type EclipseLine, OTHER_SHADOW_TONE } from "./view-model";

/** 描く区間 1 つ分の軌跡（回転座標系の x–y 平面） */
export interface PlaneLayer {
  /** `OrbitView::phases` の添字 */
  index: number;
  tone: Tone;
  points: readonly Pt[];
  /** 時刻を動かす区間でないので、細く淡く描く */
  muted: boolean;
  /** 「描く期間」の外も含む期間の全体で、細く淡く描く（`muted` と違い、図の縮尺はこれにも合わせる） */
  outside?: boolean;
  eclipses: readonly EclipseLine<Pt>[];
}

/** 印（名前つき） */
export interface PlaneMark {
  key: string;
  name: string;
  point: Pt;
}

/** 名前つきの天体の記号（惑星など。位置が無ければ描かない） */
export interface PlaneBody {
  key: string;
  name: string;
  point: Pt | null;
}

/** 見通しの線（宇宙機から地球へ）。`blocked` なら間の天体に隠れている（破線） */
export interface PlaneSight {
  from: Pt;
  to: Pt;
  blocked: boolean;
}

export interface EquiPlaneProps {
  layers: readonly PlaneLayer[];
  /** 原点のまわりを回る天体の軌跡（輪） */
  rings: readonly (readonly Pt[])[];
  marks: readonly PlaneMark[];
  /** 原点の天体の名前と半径 [m]（`tone` があればその色で塗る。太陽など） */
  origin: { name: string; radius: number; tone?: Tone };
  /** 組のもう一方の天体の名前と、時刻の位置（無ければ null。回転座標系だけ。図の外なら縁へ向けた矢印） */
  partner?: { name: string; point: Pt | null } | null;
  /** そのほかの天体（日心の図の惑星。時刻の位置に記号と名前） */
  bodies?: readonly PlaneBody[];
  /** 時刻の衛星（その区間の色） */
  satellite: { point: Pt; tone: Tone } | null;
  sight?: PlaneSight | null;
  /** 収める範囲（利用者が動かすまでの窓と、「ホームポジション」で戻る窓は、これに合わせる） */
  bounds: Bounds;
  /** 図の読み上げ名と軸の名前 */
  label: string;
  axes: { x: string; y: string };
  /** `data-testid` の接頭辞（`rotating` なら `rotating-plane`・`rotating-path` …） */
  testPrefix: string;
  /** 図の右上の、拡大・縮小の帯の隣に置くもの */
  tools?: ReactNode;
}

// 置き場所いっぱいに描く。SVG の座標は画面の px と一致する。軸の目盛りの余白を左と下に取る
const PAD = { left: 76, right: 12, top: 12, bottom: 36 };
/** 置き場所の大きさを測る前の大きさ */
const INITIAL: PlotSize = { width: 760, height: 460 };
/** 描く区画の大きさの下限 [px]（置き場所がこれより小さければはみ出す分は切れる） */
const MIN_PLOT = 40;
/** 目盛りの間隔のめやす [px]（文字が隣と重ならない間隔） */
const TICK_PX = { x: 130, y: 80 };
const FONT = 11;
/** 時刻を動かす区間でない軌跡の濃さと、「描く期間」の外の軌跡の濃さ */
export const MUTED_OPACITY = 0.45;
export const OUTSIDE_OPACITY = 0.35;

/** 層の濃さ（濃く描く層は undefined） */
export function layerOpacity(l: { muted: boolean; outside?: boolean }): number | undefined {
  if (l.outside) return OUTSIDE_OPACITY;
  return l.muted ? MUTED_OPACITY : undefined;
}

/** 層の key（時刻を動かす区間は、期間の全体と「描く期間」の中の 2 つの層になる） */
export function layerKey(l: { index: number; outside?: boolean }): string {
  return `${l.index}${l.outside ? "-outside" : ""}`;
}

const r1 = (v: number) => Math.round(v * 10) / 10;

/** 窓 `w` のときの、長さ 1 m の図の長さと、位置 [m] → 図の座標 */
function plotScale(w: Window, width: number) {
  const k = width / (2 * w.hx);
  return {
    k,
    px: (x: number) => PAD.left + (x - w.cx + w.hx) * k,
    py: (y: number) => PAD.top + (w.cy + w.hy - y) * k,
  };
}

/**
 * x–y 平面の図（SVG。回転座標系の図と日心の図が共有する）: 原点の天体・組のもう一方の天体の向き（図の外なら縁へ向けた矢印）・
 * そのほかの天体・輪（天体の軌跡）・描く区間の軌跡（蝕の区間は軌跡の下の帯）・印・時刻の衛星。
 * x と y は同じ縮尺で、置き場所の幅と高さをすべて使う。窓はドラッグ・ホイール・右上のボタンで動かせる（`usePlaneWindow`）。名前は窓の中のものだけ出す。
 * 軸の目盛りの距離は `useFormatted`（API の整形）。点は API の位置 [m] をそのまま図の座標に写す。
 */
export function EquiPlane({
  layers,
  rings,
  marks,
  origin,
  partner = null,
  bodies = [],
  satellite,
  sight = null,
  bounds,
  label,
  axes,
  testPrefix,
  tools,
}: EquiPlaneProps) {
  const clip = useId().replace(/:/g, "");
  const { ref, size } = useBoxSize<HTMLDivElement>(INITIAL);
  const W = Math.max(size.width - PAD.left - PAD.right, MIN_PLOT);
  const H = Math.max(size.height - PAD.top - PAD.bottom, MIN_PLOT);
  const box = { left: PAD.left, top: PAD.top, width: W, height: H };
  const { svg, window: w, moved, zoomBy, home, handlers } = usePlaneWindow(bounds, box);
  const { k, px, py } = plotScale(w, W);
  const xTicks = niceTicks(w.cx - w.hx, w.cx + w.hx, Math.max(W / TICK_PX.x, 2));
  const yTicks = niceTicks(w.cy - w.hy, w.cy + w.hy, Math.max(H / TICK_PX.y, 2));
  const [ox, oy] = [px(0), py(0)];
  const arrow = partner?.point ? edgeArrow([0, 0], partner.point, w) : null;
  const seen = (p: Pt | null | undefined): p is Pt => !!p && inWindow(w, p);
  return (
    <div ref={ref} className="relative h-full overflow-hidden bg-panel-2">
      <PlaneToolbar moved={moved} onZoom={zoomBy} onHome={home} tools={tools} />
      <svg
        ref={svg}
        {...handlers}
        role="img"
        aria-label={label}
        width={PAD.left + W + PAD.right}
        height={PAD.top + H + PAD.bottom}
        className="absolute top-0 left-0 cursor-grab touch-none select-none active:cursor-grabbing"
        data-testid={`${testPrefix}-plane`}
      >
        <defs>
          <clipPath id={clip}>
            <rect x={PAD.left} y={PAD.top} width={W} height={H} />
          </clipPath>
        </defs>
        <g fontSize={FONT} fill={uiVar.ink3}>
          {xTicks.map((v) => (
            <g key={`x${v}`}>
              <line x1={px(v)} x2={px(v)} y1={PAD.top} y2={PAD.top + H} stroke={uiVar.tick} />
              <TickText x={px(v)} y={PAD.top + H + 14} anchor="middle" si={v} />
            </g>
          ))}
          {yTicks.map((v) => (
            <g key={`y${v}`}>
              <line x1={PAD.left} x2={PAD.left + W} y1={py(v)} y2={py(v)} stroke={uiVar.tick} />
              <TickText x={PAD.left - 5} y={py(v) + 3.5} anchor="end" si={v} />
            </g>
          ))}
          <text x={PAD.left + W / 2} y={PAD.top + H + PAD.bottom - 5} textAnchor="middle">
            {axes.x}
          </text>
          <text transform={`translate(11 ${PAD.top + H / 2}) rotate(-90)`} textAnchor="middle">
            {axes.y}
          </text>
        </g>
        <g clipPath={`url(#${clip})`} fill="none" strokeLinejoin="round" strokeLinecap="round">
          <line x1={PAD.left} x2={PAD.left + W} y1={oy} y2={oy} stroke={uiVar.ink4} />
          <line x1={ox} x2={ox} y1={PAD.top} y2={PAD.top + H} stroke={uiVar.ink4} />
          <PlaneLines layers={layers} rings={rings} window={w} width={W} testPrefix={testPrefix} />
          {sight && (
            <SightLine from={sight.from} to={sight.to} blocked={sight.blocked} px={px} py={py} />
          )}
          <circle
            cx={ox}
            cy={oy}
            r={Math.max(origin.radius * k, 3)}
            fill={origin.tone ? toneVar[origin.tone] : uiVar.ink4}
            fillOpacity={origin.tone ? 1 : 0.35}
            stroke={uiVar.ink3}
          />
          {bodies.map(
            (b) =>
              b.point && (
                <circle
                  key={b.key}
                  data-testid={`${testPrefix}-body`}
                  cx={r1(px(b.point[0]))}
                  cy={r1(py(b.point[1]))}
                  r={4}
                  fill={uiVar.ink3}
                  stroke={uiVar.ink}
                />
              ),
          )}
          {partner?.point && !arrow && (
            <circle cx={px(partner.point[0])} cy={py(partner.point[1])} r={5} fill={uiVar.ink3} />
          )}
          {arrow && (
            <Arrow from={[ox, oy]} to={[px(arrow[0]), py(arrow[1])]} testPrefix={testPrefix} />
          )}
          {marks.map((mk) => (
            <path
              key={mk.key}
              data-testid={`${testPrefix}-mark`}
              d={`M${px(mk.point[0])} ${py(mk.point[1]) - 5}l5 5l-5 5l-5 -5Z`}
              fill={uiVar.ink}
            />
          ))}
          {satellite && (
            <circle
              data-testid={`${testPrefix}-satellite`}
              cx={r1(px(satellite.point[0]))}
              cy={r1(py(satellite.point[1]))}
              r={5}
              fill={toneVar[satellite.tone]}
              stroke={uiVar.ink}
              strokeWidth={1.5}
            />
          )}
        </g>
        <g fontSize={FONT} fill={uiVar.ink}>
          {seen([0, 0]) && (
            <text x={ox + 6} y={oy - 6}>
              {origin.name}
            </text>
          )}
          {bodies.map(
            (b) =>
              seen(b.point) && (
                <text key={b.key} x={px(b.point[0]) + 7} y={py(b.point[1]) - 6}>
                  {b.name}
                </text>
              ),
          )}
          {partner && (
            <PartnerLabel
              testPrefix={testPrefix}
              name={partner.name}
              right={PAD.left + W * 0.7}
              at={
                arrow
                  ? [px(arrow[0]), py(arrow[1])]
                  : seen(partner.point)
                    ? [px(partner.point[0]), py(partner.point[1])]
                    : null
              }
            />
          )}
          {marks
            .filter((mk) => seen(mk.point))
            .map((mk) => (
              <text key={mk.key} x={px(mk.point[0]) + 8} y={py(mk.point[1]) + 3.5}>
                {mk.name}
              </text>
            ))}
        </g>
      </svg>
    </div>
  );
}

/**
 * 輪（天体の軌跡）と、描く区間の軌跡・蝕の帯。何周もする軌道は点が多いので、時刻が進んでも作り直さないよう memo にする
 * （`layers` と `rings` は、時刻が変わっても同じ配列を渡す）。
 */
const PlaneLines = memo(function PlaneLines({
  layers,
  rings,
  window,
  width,
  testPrefix,
}: Pick<EquiPlaneProps, "layers" | "rings" | "testPrefix"> & {
  window: Window;
  /** 描く区画の幅 [px] */
  width: number;
}) {
  const { px, py } = plotScale(window, width);
  const line = (pts: readonly Pt[]) => pts.map(([x, y]) => `${r1(px(x))},${r1(py(y))}`).join(" ");
  return (
    <>
      {rings.map((pts, i) => (
        <polyline
          // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
          key={i}
          data-testid={`${testPrefix}-ring`}
          points={line(pts)}
          stroke={uiVar.ink4}
          strokeWidth={1}
          strokeDasharray="4 3"
        />
      ))}
      {layers.map((l) => (
        <g key={layerKey(l)} opacity={layerOpacity(l)}>
          {l.eclipses.map((e, i) => (
            <polyline
              // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
              key={i}
              points={line(e.points)}
              stroke={e.other ? toneVar[OTHER_SHADOW_TONE] : uiVar.ink}
              strokeWidth={6}
              opacity={e.kind === "umbra" ? 0.5 : 0.2}
            />
          ))}
          <polyline
            data-testid={`${testPrefix}-path`}
            points={line(l.points)}
            stroke={toneVar[l.tone]}
            strokeWidth={l.muted || l.outside ? 1 : 1.75}
          />
        </g>
      ))}
    </>
  );
});

/** 図の右上の、縮小・拡大・ホームポジション（軌跡に合わせた窓へ）・操作の案内。3D の図と同じ並び */
function PlaneToolbar({
  moved,
  onZoom,
  onHome,
  tools,
}: {
  moved: boolean;
  tools: ReactNode;
  onZoom: (factor: number) => void;
  onHome: () => void;
}) {
  const L = useT().systems.layout3d;
  return (
    <ViewCorner before={tools}>
      <ViewToolbar className="bg-panel/90">
        <ViewButton label={L.zoomOut} onClick={() => onZoom(1 / NOTCH_ZOOM_STEP)}>
          <ZoomOut size={14} aria-hidden />
        </ViewButton>
        <ViewButton label={L.zoomIn} onClick={() => onZoom(NOTCH_ZOOM_STEP)}>
          <ZoomIn size={14} aria-hidden />
        </ViewButton>
        <ViewButton label={L.home} disabled={!moved} onClick={onHome}>
          <House size={14} aria-hidden />
        </ViewButton>
        <ViewHelp view="plane" />
      </ViewToolbar>
    </ViewCorner>
  );
}

/** 見通しの線（隠れている間は赤い破線） */
function SightLine({
  from,
  to,
  blocked,
  px,
  py,
}: PlaneSight & { px: (x: number) => number; py: (y: number) => number }) {
  return (
    <line
      data-testid="sight-line"
      data-blocked={blocked}
      x1={px(from[0])}
      y1={py(from[1])}
      x2={px(to[0])}
      y2={py(to[1])}
      stroke={blocked ? toneVar.red : uiVar.ink3}
      strokeWidth={1}
      strokeDasharray={blocked ? "3 4" : undefined}
    />
  );
}

/** 目盛りの距離（API の整形。単位は API が選ぶ） */
function TickText({
  x,
  y,
  anchor,
  si,
}: {
  x: number;
  y: number;
  anchor: "middle" | "end";
  si: number;
}) {
  const text = useFormatted(si, "Length");
  return (
    <text x={x} y={y} textAnchor={anchor}>
      {text ?? ""}
    </text>
  );
}

/** 組のもう一方の天体の名前（記号・矢印の先の近く。縁に寄るときは内側へ） */
function PartnerLabel({
  name,
  at,
  right,
  testPrefix,
}: {
  name: string;
  /** これより右なら、名前を左へ向けて書く [px] */
  right: number;
  at: [number, number] | null;
  testPrefix: string;
}) {
  if (!at) return null;
  const left = at[0] > right;
  const down = at[1] < PAD.top + 14;
  return (
    <text
      data-testid={`${testPrefix}-partner`}
      x={left ? at[0] - 8 : at[0] + 8}
      y={down ? at[1] + 14 : at[1] - 6}
      textAnchor={left ? "end" : "start"}
    >
      {name}
    </text>
  );
}

/** 矢印（線と矢じり） */
function Arrow({
  from,
  to,
  testPrefix,
}: {
  from: [number, number];
  to: [number, number];
  testPrefix: string;
}) {
  const [dx, dy] = [to[0] - from[0], to[1] - from[1]];
  const n = Math.hypot(dx, dy) || 1;
  const [ux, uy] = [dx / n, dy / n];
  const head = 9;
  const base: Pt = [to[0] - ux * head, to[1] - uy * head];
  return (
    <g stroke={uiVar.ink3} strokeWidth={1.5} fill={uiVar.ink3}>
      <line x1={from[0]} y1={from[1]} x2={to[0]} y2={to[1]} />
      <path
        data-testid={`${testPrefix}-partner-arrow`}
        d={`M${to[0]} ${to[1]}L${base[0] - uy * 4} ${base[1] + ux * 4}L${base[0] + uy * 4} ${base[1] - ux * 4}Z`}
        stroke="none"
      />
    </g>
  );
}
