import { Pause, Play } from "lucide-react";
import { useT } from "@/i18n";
import { NativeSelect } from "@/kit/forms/NativeSelect";
import { RangeInput } from "@/kit/forms/RangeInput";
import { useFormatted } from "@/quantity/use-formatted";
import { Button } from "@/ui/button";
import { RATES } from "./use-playback";

/** 時刻の操作: 再生・一時停止、速さ、スライダー（区間の始めから `span` 秒まで）。`span` が 0 なら動かせない */
export function TimeControl({
  t,
  span,
  step,
  onChange,
  playing,
  onPlaying,
  rate,
  onRate,
}: {
  /** 区間の始めからの時刻 [s] */
  t: number;
  span: number;
  /** スライダーの刻み [s] */
  step: number;
  onChange: (t: number) => void;
  playing: boolean;
  onPlaying: (playing: boolean) => void;
  /** 実時間に対する速さの倍率 */
  rate: number;
  onRate: (rate: number) => void;
}) {
  const m = useT().conditions.viewer.time;
  const off = !(span > 0);
  // 実時間の 1 秒で進む時間（単位は API が選ぶ）
  const perSecond = useFormatted(rate, "Time");
  return (
    <fieldset className="m-0 flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2 border-0 p-0">
      <legend className="sr-only">{m.group}</legend>
      <Button variant="outline" size="sm" disabled={off} onClick={() => onPlaying(!playing)}>
        {playing ? <Pause size={13} aria-hidden /> : <Play size={13} aria-hidden />}
        {playing ? m.pause : m.play}
      </Button>
      <RangeInput
        aria-label={m.slider}
        disabled={off}
        min={0}
        max={off ? 1 : span}
        step={off ? 1 : step}
        value={off ? 0 : Math.min(t, span)}
        onChange={onChange}
        className="min-w-40 flex-1"
      />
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
    </fieldset>
  );
}
