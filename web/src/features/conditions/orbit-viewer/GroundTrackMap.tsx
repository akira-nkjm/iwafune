import { memo, useMemo } from "react";
import type { OrbitViewStation } from "@/api/types";
import { useT } from "@/i18n";
import { type Tone, toneVar, uiVar } from "@/lib/tone";
import { layerKey, layerOpacity } from "./EquiPlane";
import { type footprintsAt, stationTone } from "./overlay-model";
import type { PlotSize } from "./plane-window";
import { useBoxSize } from "./use-box-size";
import { type EclipseLine, type LonLat, OTHER_SHADOW_TONE } from "./view-model";

/** 描く区間 1 つ分の地上軌跡 */
export interface TrackLayer {
  /** `OrbitView::phases` の添字 */
  index: number;
  tone: Tone;
  /** 時刻を動かす区間でないので、細く淡く描く */
  muted: boolean;
  /** 「描く期間」の外も含む期間の全体で、細く淡く描く */
  outside?: boolean;
  segments: readonly (readonly LonLat[])[];
  /** 地上軌跡の上の蝕の区間（本影・半影） */
  eclipses: readonly EclipseLine<LonLat>[];
  visibility: readonly { id: string; tone: Tone; segments: readonly LonLat[][] }[];
}

// 等距円筒図法: 経度 1° と緯度 1° を同じ長さにする。図の周りに軸の目盛りの余白を取る（SVG の座標は画面の px と一致する）
const PAD = { left: 44, right: 14, top: 10, bottom: 34 };
/** 置き場所の大きさを測る前の大きさ（経度 1° が 2 px） */
const INITIAL: PlotSize = {
  width: PAD.left + 720 + PAD.right,
  height: PAD.top + 360 + PAD.bottom,
};
const FONT = 11;
/** 格子線の間隔 [deg] */
const GRID_DEG = 30;
const LONS = Array.from({ length: 360 / GRID_DEG + 1 }, (_, i) => -180 + i * GRID_DEG);
const LATS = Array.from({ length: 180 / GRID_DEG + 1 }, (_, i) => -90 + i * GRID_DEG);

const r1 = (v: number) => Math.round(v * 10) / 10;

/** 経度・緯度 [deg] → 図の座標 [px] */
interface Projection {
  /** 1° の長さ [px] */
  scale: number;
  px: (lon: number) => number;
  py: (lat: number) => number;
  polyline: (pts: readonly LonLat[]) => string;
}

/** 置き場所に世界全体が収まる最も大きい縮尺。余った分は左右（上下）に等しく空ける */
function projection({ width, height }: PlotSize): Projection {
  const [w, h] = [width - PAD.left - PAD.right, height - PAD.top - PAD.bottom];
  const scale = Math.max(Math.min(w / 360, h / 180), 0.1);
  const left = PAD.left + Math.max(w - 360 * scale, 0) / 2;
  const top = PAD.top + Math.max(h - 180 * scale, 0) / 2;
  const px = (lon: number) => left + (lon + 180) * scale;
  const py = (lat: number) => top + (90 - lat) * scale;
  return {
    scale,
    px,
    py,
    polyline: (pts) => pts.map(([lo, la]) => `${r1(px(lo))},${r1(py(la))}`).join(" "),
  };
}

/**
 * 地上軌跡の地図（SVG）: 等距円筒図法（経度 −180〜180、緯度 −90〜90）の格子線・海岸線と、描く区間の軌跡・蝕の区間・地上局・直下点。
 * 置き場所に収まる最も大きい縮尺で描き、文字と記号の大きさは変えない。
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
  const { ref, size } = useBoxSize<HTMLDivElement>(INITIAL);
  const to = useMemo(() => projection(size), [size]);
  const { px, py } = to;
  return (
    <div ref={ref} className="relative h-full overflow-hidden bg-panel-2">
      <svg
        role="img"
        aria-label={m.map}
        width={size.width}
        height={size.height}
        className="absolute top-0 left-0"
        data-testid="ground-track-map"
      >
        <Graticule to={to} lon={m.lon} lat={m.lat} tick={m.tick} />
        <Coastline to={to} lines={coastline} />
        <TrackLines to={to} layers={layers} />
        {footprints.map((f) => (
          <path
            key={f.id}
            data-testid="visibility-footprint"
            d={f.outline}
            transform={`translate(${px(0)} ${py(0)}) scale(${to.scale / f.mapUnitsPerDeg} ${-to.scale / f.mapUnitsPerDeg})`}
            fill="none"
            stroke={toneVar[f.tone]}
            strokeWidth={1.5}
            strokeDasharray="3 3"
            vectorEffect="non-scaling-stroke"
          />
        ))}
        {stations.map((s, i) => (
          <Station key={s.id} to={to} station={s} tone={stationTone(i)} />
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
    </div>
  );
}

/** 海岸線（時刻が進んでも描き直さないよう memo にする） */
const Coastline = memo(function Coastline({
  to,
  lines,
}: {
  to: Projection;
  lines: readonly (readonly LonLat[])[];
}) {
  if (lines.length === 0) return null;
  return (
    <path
      data-testid="coastline"
      d={lines.map((l) => `M${to.polyline(l)}`).join("")}
      fill="none"
      stroke={uiVar.ink4}
      strokeWidth={1}
      strokeLinejoin="round"
    />
  );
});

/** 描く区間の軌跡・蝕の帯・地上局の可視の区間（時刻が進んでも描き直さないよう memo にする） */
const TrackLines = memo(function TrackLines({
  to: { polyline },
  layers,
}: {
  to: Projection;
  layers: readonly TrackLayer[];
}) {
  return layers.map((l) => (
    <g
      key={layerKey(l)}
      fill="none"
      strokeLinejoin="round"
      strokeLinecap="round"
      opacity={layerOpacity(l)}
    >
      {l.eclipses.map((e, k) => (
        // 蝕の区間は軌跡の下に太い帯として敷く（本影は濃く、半影は淡く）
        <polyline
          // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
          key={k}
          points={polyline(e.points)}
          stroke={e.other ? toneVar[OTHER_SHADOW_TONE] : uiVar.ink}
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
          strokeWidth={l.muted || l.outside ? 1 : 1.75}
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
  to: { px, py },
  lon,
  lat,
  tick,
}: {
  to: Projection;
  lon: string;
  lat: string;
  /** 目盛りの文字（辞書の `viewer.tick`） */
  tick: (deg: number) => string;
}) {
  return (
    <g fontSize={FONT} fill={uiVar.ink3}>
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
          <text x={px(v)} y={py(-90) + 14} textAnchor="middle">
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
      <text x={px(0)} y={py(-90) + 29} textAnchor="middle">
        {lon}
      </text>
      <text transform={`translate(${px(-180) - 33} ${py(0)}) rotate(-90)`} textAnchor="middle">
        {lat}
      </text>
    </g>
  );
}

/** 地上局の記号（ひし形）と名前（右の端に近いときは左へ向けて書く） */
function Station({
  to: { px, py },
  station,
  tone,
}: {
  to: Projection;
  station: OrbitViewStation;
  tone: Tone;
}) {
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
        fontSize={FONT}
        fill={uiVar.ink}
        textAnchor={left ? "end" : "start"}
      >
        {station.name}
      </text>
    </g>
  );
}
