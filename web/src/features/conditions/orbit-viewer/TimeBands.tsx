import { memo } from "react";
import { uiVar } from "@/lib/tone";
import type { TimeWindow } from "./drawn-span";

/** 帯の高さ [px]。蝕は上、描いている期間は下の線 */
const HEIGHT = 8;
/** 帯の横の座標（期間の全体） */
const WIDE = 1000;

/** 期間に対する比の範囲の並び */
type Ranges = readonly (readonly [number, number])[];

const rects = (ranges: Ranges, y: number, h: number) =>
  ranges
    .map(([a, b]) => `M${a * WIDE} ${y}H${Math.max(b, a + 1 / WIDE) * WIDE}V${y + h}H${a * WIDE}Z`)
    .join("");

/**
 * スライダーの下の帯: 期間の中の蝕（本影は濃く、半影は淡く）と、今濃く描いている範囲。スライダーのつまみの中心が通る範囲に
 * 合わせるため、左右をつまみの半径だけ空ける。値は読み出しと「描く期間」の選択にもあるので、読み上げからは外す。
 */
export function TimeBands({
  span,
  umbra,
  penumbra,
  within,
}: {
  /** 期間の長さ [s] */
  span: number;
  /** 蝕の範囲（期間に対する比） */
  umbra: Ranges;
  penumbra: Ranges;
  /** 濃く描いている範囲（全体なら null） */
  within: TimeWindow | null;
}) {
  return (
    <div className="px-2">
      <svg
        aria-hidden
        data-testid="time-bands"
        viewBox={`0 0 ${WIDE} ${HEIGHT}`}
        preserveAspectRatio="none"
        className="block w-full"
        height={HEIGHT}
      >
        <EclipseBand ranges={penumbra} opacity={0.2} />
        <EclipseBand ranges={umbra} opacity={0.5} />
        {within && span > 0 && (
          <path
            data-testid="time-band-drawn"
            d={rects([[within.from / span, within.to / span]], 5, 3)}
            fill="var(--color-accent)"
          />
        )}
      </svg>
    </div>
  );
}

/** 蝕の帯（何千回もあるので、時刻が進んでも作り直さないよう memo にする） */
const EclipseBand = memo(function EclipseBand({
  ranges,
  opacity,
}: {
  ranges: Ranges;
  opacity: number;
}) {
  return <path d={rects(ranges, 0, 4)} fill={uiVar.ink} opacity={opacity} />;
});
