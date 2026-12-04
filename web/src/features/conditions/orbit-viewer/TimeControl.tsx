import { Pause, Play } from "lucide-react";
import { useT } from "@/i18n";
import { RangeInput } from "@/kit/forms/RangeInput";
import { Segmented } from "@/kit/selection/Segmented";
import { Button } from "@/ui/button";
import { SPEEDS, type Speed } from "./use-playback";

/** 時刻の操作: 再生・一時停止、速さ、スライダー（区間の始めから `span` 秒まで）。`span` が 0 なら動かせない */
export function TimeControl({
  t,
  span,
  onChange,
  playing,
  onPlaying,
  speed,
  onSpeed,
}: {
  /** 区間の始めからの時刻 [s] */
  t: number;
  span: number;
  onChange: (t: number) => void;
  playing: boolean;
  onPlaying: (playing: boolean) => void;
  speed: Speed;
  onSpeed: (speed: Speed) => void;
}) {
  const m = useT().conditions.viewer.time;
  const off = !(span > 0);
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
        step={off ? 1 : span / 1000}
        value={off ? 0 : Math.min(t, span)}
        onChange={onChange}
        className="min-w-40 flex-1"
      />
      <Segmented
        size="sm"
        label={m.speed}
        value={String(speed)}
        options={SPEEDS.map((s) => ({ value: String(s), label: `×${s}` }))}
        onChange={(v) => {
          const next = SPEEDS.find((s) => String(s) === v);
          if (next !== undefined) onSpeed(next);
        }}
      />
    </fieldset>
  );
}
