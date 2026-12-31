import { Pause, Play, StepBack, StepForward } from "lucide-react";
import type { ComponentProps } from "react";
import { useT } from "@/i18n";
import { NativeSelect } from "@/kit/forms/NativeSelect";
import { RangeInput } from "@/kit/forms/RangeInput";
import { useFormatted } from "@/quantity/use-formatted";
import { Button } from "@/ui/button";
import type { DrawnSpan } from "./drawn-span";
import { stepRevolution } from "./revolutions";
import { TimeBands } from "./TimeBands";
import { RATES } from "./use-playback";

/** 時刻の操作: 再生・一時停止、周回の送り、速さ、描く期間と、スライダー（区間の始めから `span` 秒まで）。`span` が 0 なら動かせない */
export function TimeControl({
  t,
  span,
  step,
  starts,
  onChange,
  playing,
  onPlaying,
  rate,
  onRate,
  drawn,
  bands,
}: {
  /** 区間の始めからの時刻 [s] */
  t: number;
  span: number;
  /** スライダーの刻み [s] */
  step: number;
  /** 何周もする軌道の、各周回の始めの時刻（空なら周回の送りを出さない） */
  starts: readonly number[];
  onChange: (t: number) => void;
  playing: boolean;
  onPlaying: (playing: boolean) => void;
  /** 実時間に対する速さの倍率 */
  rate: number;
  onRate: (rate: number) => void;
  /** 描く期間の選択（`options` が空なら出さない）と、代わりに出す文（1 周だけを描く軌道） */
  drawn: {
    options: readonly DrawnSpan[];
    value: DrawnSpan;
    onChange: (value: DrawnSpan) => void;
    note?: string;
  };
  /** スライダーの下の帯（描いている期間と蝕） */
  bands: ComponentProps<typeof TimeBands>;
}) {
  const m = useT().conditions.viewer.time;
  const off = !(span > 0);
  // 実時間の 1 秒で進む時間（単位は API が選ぶ）
  const perSecond = useFormatted(rate, "Time");
  const total = useFormatted(span, "Time");
  return (
    <fieldset className="m-0 flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2 border-0 p-0">
      <legend className="sr-only">{m.group}</legend>
      <Button variant="outline" size="sm" disabled={off} onClick={() => onPlaying(!playing)}>
        {playing ? <Pause size={13} aria-hidden /> : <Play size={13} aria-hidden />}
        {playing ? m.pause : m.play}
      </Button>
      {starts.length > 0 && (
        <div className="flex items-center gap-1">
          <Button
            variant="outline"
            size="icon-sm"
            title={m.back}
            aria-label={m.back}
            disabled={off || t <= 0}
            onClick={() => onChange(stepRevolution(starts, span, t, -1))}
          >
            <StepBack size={13} aria-hidden />
          </Button>
          <Button
            variant="outline"
            size="icon-sm"
            title={m.forward}
            aria-label={m.forward}
            disabled={off || t >= span}
            onClick={() => onChange(stepRevolution(starts, span, t, 1))}
          >
            <StepForward size={13} aria-hidden />
          </Button>
        </div>
      )}
      <div className="flex items-center gap-2">
        <NativeSelect
          size="sm"
          aria-label={m.speed}
          value={String(rate)}
          options={RATES.map((r) => ({ value: String(r.rate), label: r.label }))}
          onChange={(e) => {
            const next = RATES.find((r) => String(r.rate) === e.currentTarget.value);
            if (next) onRate(next.rate);
          }}
        />
        <span className="num text-ink-3 text-xs" data-testid="viewer-rate">
          {perSecond ? m.perSecond(perSecond) : ""}
        </span>
      </div>
      <div className="ml-auto text-ink-3 text-xs" data-testid="viewer-drawn-span">
        {drawn.options.length > 0 ? (
          <span className="flex items-center gap-2">
            <span aria-hidden>{m.drawn.label}</span>
            <NativeSelect
              size="sm"
              aria-label={m.drawn.label}
              value={drawn.value}
              options={drawn.options.map((value) => ({ value, label: m.drawn[value] }))}
              onChange={(e) => {
                const next = drawn.options.find((o) => o === e.currentTarget.value);
                if (next) drawn.onChange(next);
              }}
            />
          </span>
        ) : (
          drawn.note
        )}
      </div>
      <div className="flex w-full items-start gap-3">
        <div className="min-w-0 flex-1">
          <RangeInput
            aria-label={m.slider}
            disabled={off}
            min={0}
            max={off ? 1 : span}
            step={off ? 1 : step}
            value={off ? 0 : Math.min(t, span)}
            onChange={onChange}
            className="block h-5 w-full"
          />
          <TimeBands {...bands} />
        </div>
        <span className="num text-ink-3 text-xs leading-5">{off ? "" : total}</span>
      </div>
    </fieldset>
  );
}
