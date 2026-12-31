import { memo } from "react";
import type { OrbitViewStation } from "@/api/types";
import { useT } from "@/i18n";
import { type Tone, toneVar, uiVar } from "@/lib/tone";
import { type footprintsAt, stationTone } from "./overlay-model";
import type { EclipseLine, LonLat } from "./view-model";

/** 描く区間 1 つ分の地上軌跡 */
export interface TrackLayer {
  /** `OrbitView::phases` の添字 */
  index: number;
  tone: Tone;
  segments: readonly (readonly LonLat[])[];
  /** 地上軌跡の上の蝕の区間（本影・半影） */
  eclipses: readonly EclipseLine<LonLat>[];
  visibility: readonly { id: string; tone: Tone; segments: readonly LonLat[][] }[];
}

// 等距円筒図法: 経度 1° と緯度 1° を同じ長さ（2 単位）にする。図の周りに軸の目盛りの余白を取る
const SCALE = 2;
const PAD = { left: 44, right: 10, top: 10, bottom: 30 };
const PLOT_W = 360 * SCALE;
const PLOT_H = 180 * SCALE;
const VIEW_W = PAD.left + PLOT_W + PAD.right;
const VIEW_H = PAD.top + PLOT_H + PAD.bottom;
/** 格子線の間隔 [deg] */
const GRID_DEG = 30;
const LONS = Array.from({ length: 360 / GRID_DEG + 1 }, (_, i) => -180 + i * GRID_DEG);
const LATS = Array.from({ length: 180 / GRID_DEG + 1 }, (_, i) => -90 + i * GRID_DEG);

const px = (lon: number) => PAD.left + (lon + 180) * SCALE;
const py = (lat: number) => PAD.top + (90 - lat) * SCALE;
const r1 = (v: number) => Math.round(v * 10) / 10;
const polyline = (pts: readonly LonLat[]) =>
  pts.map(([lo, la]) => `${r1(px(lo))},${r1(py(la))}`).join(" ");

/**
 * 地上軌跡の地図（SVG）: 等距円筒図法（経度 −180〜180、緯度 −90〜90）の格子線・海岸線と、描く区間の軌跡・蝕の区間・地上局・直下点。
 * 点は API の経度・緯度 [deg] をそのまま図の座標に写す。
 */
export function GroundTrackMap({
  coastline,
  layers,
  stations,
  footprints,
  point,
}: {
  /** 海岸線の折れ線（地球でないときは空） */
  coastline: readonly (readonly LonLat[])[];
  layers: readonly TrackLayer[];
  stations: readonly OrbitViewStation[];
  footprints: ReturnType<typeof footprintsAt>;
  /** 時刻の直下点（その区間の色で描く） */
  point: { lonLat: LonLat; tone: Tone } | null;
}) {
  const m = useT().conditions.viewer;
  return (
    <svg
      role="img"
      aria-label={m.map}
      viewBox={`0 0 ${VIEW_W} ${VIEW_H}`}
      className="h-auto w-full bg-panel-2"
      data-testid="ground-track-map"
    >
      <Graticule lon={m.lon} lat={m.lat} tick={m.tick} />
      <Coastline lines={coastline} />
      <TrackLines layers={layers} />
      {footprints.map((f) => (
        <path
          key={f.id}
          data-testid="visibility-footprint"
          d={f.outline}
          transform={`translate(${px(0)} ${py(0)}) scale(${SCALE / f.mapUnitsPerDeg} ${-SCALE / f.mapUnitsPerDeg})`}
          fill="none"
          stroke={toneVar[f.tone]}
          strokeWidth={1.5}
          strokeDasharray="3 3"
          vectorEffect="non-scaling-stroke"
        />
      ))}
      {stations.map((s, i) => (
        <Station key={s.id} station={s} tone={stationTone(i)} />
      ))}
      {point && (
        <circle
          data-testid="sub-satellite-point"
          cx={r1(px(point.lonLat[0]))}
          cy={r1(py(point.lonLat[1]))}
          r={5}
          fill={toneVar[point.tone]}
          stroke={uiVar.ink}
          strokeWidth={1.5}
        />
      )}
    </svg>
  );
}

/** 海岸線（時刻が進んでも描き直さないよう memo にする） */
const Coastline = memo(function Coastline({ lines }: { lines: readonly (readonly LonLat[])[] }) {
  if (lines.length === 0) return null;
  return (
    <path
      data-testid="coastline"
      d={lines.map((l) => `M${polyline(l)}`).join("")}
      fill="none"
      stroke={uiVar.ink4}
      strokeWidth={1}
      strokeLinejoin="round"
    />
  );
});

/** 描く区間の軌跡・蝕の帯・地上局の可視の区間（時刻が進んでも描き直さないよう memo にする） */
const TrackLines = memo(function TrackLines({ layers }: { layers: readonly TrackLayer[] }) {
  return layers.map((l) => (
    <g key={l.index} fill="none" strokeLinejoin="round" strokeLinecap="round">
      {l.eclipses.map((e, k) => (
        // 蝕の区間は軌跡の下に太い帯として敷く（本影は濃く、半影は淡く）
        <polyline
          // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
          key={k}
          points={polyline(e.points)}
          stroke={uiVar.ink}
          strokeWidth={6}
          opacity={e.kind === "umbra" ? 0.5 : 0.2}
        />
      ))}
      {l.segments.map((seg, k) => (
        <polyline
          // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
          key={k}
          points={polyline(seg)}
          stroke={toneVar[l.tone]}
          strokeWidth={1.75}
        />
      ))}
      {l.visibility.map((station, i) => (
        <g key={station.id} data-testid="station-visibility" stroke={toneVar[station.tone]}>
          {station.segments.map((segment, j) => (
            <polyline
              // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
              key={j}
              points={polyline(segment)}
              strokeWidth={3.5}
              strokeDasharray="5 4"
              strokeDashoffset={i * 3}
            />
          ))}
        </g>
      ))}
    </g>
  ));
});

/** 格子線と、軸の目盛り・軸の名前 */
function Graticule({
  lon,
  lat,
  tick,
}: {
  lon: string;
  lat: string;
  /** 目盛りの文字（辞書の `viewer.tick`） */
  tick: (deg: number) => string;
}) {
  return (
    <g fontSize={10} fill={uiVar.ink3}>
      {LONS.map((v) => (
        <g key={`lon${v}`}>
          <line
            x1={px(v)}
            x2={px(v)}
            y1={py(90)}
            y2={py(-90)}
            stroke={uiVar.tick}
            strokeWidth={1}
          />
          <text x={px(v)} y={py(-90) + 13} textAnchor="middle">
            {tick(v)}
          </text>
        </g>
      ))}
      {LATS.map((v) => (
        <g key={`lat${v}`}>
          <line
            x1={px(-180)}
            x2={px(180)}
            y1={py(v)}
            y2={py(v)}
            stroke={v === 0 ? uiVar.ink4 : uiVar.tick}
            strokeWidth={1}
          />
          <text x={px(-180) - 5} y={py(v) + 3.5} textAnchor="end">
            {tick(v)}
          </text>
        </g>
      ))}
      <text x={px(0)} y={VIEW_H - 3} textAnchor="middle">
        {lon}
      </text>
      <text transform={`translate(11 ${py(0)}) rotate(-90)`} textAnchor="middle">
        {lat}
      </text>
    </g>
  );
}

/** 地上局の記号（ひし形）と名前（右の端に近いときは左へ向けて書く） */
function Station({ station, tone }: { station: OrbitViewStation; tone: Tone }) {
  const x = r1(px(station.longitude_deg));
  const y = r1(py(station.latitude_deg));
  const left = station.longitude_deg > 120;
  return (
    <g>
      <path
        d={`M${x} ${y - 4}L${x + 4} ${y}L${x} ${y + 4}L${x - 4} ${y}Z`}
        fill={toneVar[tone]}
        stroke="none"
      />
      <text
        x={left ? x - 7 : x + 7}
        y={y + 3.5}
        fontSize={10}
        fill={uiVar.ink}
        textAnchor={left ? "end" : "start"}
      >
        {station.name}
      </text>
    </g>
  );
}
