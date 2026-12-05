import { useId } from "react";
import { type Tone, toneVar, uiVar } from "@/lib/tone";
import { useFormatted } from "@/quantity/use-formatted";
import { edgeArrow, niceTicks, type Pt, type Window } from "./rotating-model";
import type { EclipseLine } from "./view-model";

/** 描く区間 1 つ分の軌跡（回転座標系の x–y 平面） */
export interface PlaneLayer {
  /** `OrbitView::phases` の添字 */
  index: number;
  tone: Tone;
  points: readonly Pt[];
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
  window: Window;
  /** 図の読み上げ名と軸の名前 */
  label: string;
  axes: { x: string; y: string };
  /** `data-testid` の接頭辞（`rotating` なら `rotating-plane`・`rotating-path` …） */
  testPrefix: string;
}

// 正方形の図（x と y を同じ縮尺で描く）。軸の目盛りの余白を左と下に取る
const PLOT = 520;
const PAD = { left: 76, right: 12, top: 12, bottom: 34 };
const VIEW_W = PAD.left + PLOT + PAD.right;
const VIEW_H = PAD.top + PLOT + PAD.bottom;
const r1 = (v: number) => Math.round(v * 10) / 10;

/**
 * x–y 平面の図（SVG。回転座標系の図と日心の図が共有する）: 原点の天体・組のもう一方の天体の向き（図の外なら縁へ向けた矢印）・
 * そのほかの天体・輪（天体の軌跡）・描く区間の軌跡（蝕の区間は軌跡の下の帯）・印・時刻の衛星。
 * x と y は同じ縮尺。軸の目盛りの距離は `useFormatted`（API の整形）。点は API の位置 [m] をそのまま図の座標に写す。
 */
export function EquiPlane({
  layers,
  rings,
  marks,
  origin,
  partner = null,
  bodies = [],
  satellite,
  window: w,
  label,
  axes,
  testPrefix,
}: EquiPlaneProps) {
  const clip = useId().replace(/:/g, "");
  const k = PLOT / (2 * w.half);
  const px = (x: number) => PAD.left + (x - w.cx + w.half) * k;
  const py = (y: number) => PAD.top + (w.cy + w.half - y) * k;
  const line = (pts: readonly Pt[]) => pts.map(([x, y]) => `${r1(px(x))},${r1(py(y))}`).join(" ");
  const xTicks = niceTicks(w.cx - w.half, w.cx + w.half);
  const yTicks = niceTicks(w.cy - w.half, w.cy + w.half);
  const [ox, oy] = [px(0), py(0)];
  const arrow = partner?.point ? edgeArrow([0, 0], partner.point, w) : null;
  return (
    <svg
      role="img"
      aria-label={label}
      viewBox={`0 0 ${VIEW_W} ${VIEW_H}`}
      className="h-auto w-full bg-panel-2"
      data-testid={`${testPrefix}-plane`}
    >
      <defs>
        <clipPath id={clip}>
          <rect x={PAD.left} y={PAD.top} width={PLOT} height={PLOT} />
        </clipPath>
      </defs>
      <g fontSize={10} fill={uiVar.ink3}>
        {xTicks.map((v) => (
          <g key={`x${v}`}>
            <line x1={px(v)} x2={px(v)} y1={PAD.top} y2={PAD.top + PLOT} stroke={uiVar.tick} />
            <TickText x={px(v)} y={PAD.top + PLOT + 13} anchor="middle" si={v} />
          </g>
        ))}
        {yTicks.map((v) => (
          <g key={`y${v}`}>
            <line x1={PAD.left} x2={PAD.left + PLOT} y1={py(v)} y2={py(v)} stroke={uiVar.tick} />
            <TickText x={PAD.left - 5} y={py(v) + 3.5} anchor="end" si={v} />
          </g>
        ))}
        <text x={PAD.left + PLOT / 2} y={VIEW_H - 3} textAnchor="middle">
          {axes.x}
        </text>
        <text transform={`translate(11 ${PAD.top + PLOT / 2}) rotate(-90)`} textAnchor="middle">
          {axes.y}
        </text>
      </g>
      <g clipPath={`url(#${clip})`} fill="none" strokeLinejoin="round" strokeLinecap="round">
        <line x1={PAD.left} x2={PAD.left + PLOT} y1={oy} y2={oy} stroke={uiVar.ink4} />
        <line x1={ox} x2={ox} y1={PAD.top} y2={PAD.top + PLOT} stroke={uiVar.ink4} />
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
          <g key={l.index}>
            {l.eclipses.map((e, i) => (
              <polyline
                // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
                key={i}
                points={line(e.points)}
                stroke={uiVar.ink}
                strokeWidth={6}
                opacity={e.kind === "umbra" ? 0.5 : 0.2}
              />
            ))}
            <polyline
              data-testid={`${testPrefix}-path`}
              points={line(l.points)}
              stroke={toneVar[l.tone]}
              strokeWidth={1.75}
            />
          </g>
        ))}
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
      <g fontSize={10} fill={uiVar.ink}>
        <text x={ox + 6} y={oy - 6}>
          {origin.name}
        </text>
        {bodies.map(
          (b) =>
            b.point && (
              <text key={b.key} x={px(b.point[0]) + 7} y={py(b.point[1]) - 6}>
                {b.name}
              </text>
            ),
        )}
        {partner && (
          <PartnerLabel
            testPrefix={testPrefix}
            name={partner.name}
            at={
              arrow
                ? [px(arrow[0]), py(arrow[1])]
                : partner.point
                  ? [px(partner.point[0]), py(partner.point[1])]
                  : null
            }
          />
        )}
        {marks.map((mk) => (
          <text key={mk.key} x={px(mk.point[0]) + 8} y={py(mk.point[1]) + 3.5}>
            {mk.name}
          </text>
        ))}
      </g>
    </svg>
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
  testPrefix,
}: {
  name: string;
  at: [number, number] | null;
  testPrefix: string;
}) {
  if (!at) return null;
  const left = at[0] > PAD.left + PLOT * 0.7;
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
