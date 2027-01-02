import { useId } from "react";
import type { JointMotionView } from "@/api/types";
import { useT } from "@/i18n";
import { DetailSection } from "@/kit/detail/DetailSection";
import { RangeInput } from "@/kit/forms/RangeInput";
import { Button } from "@/ui/button";
import { angleRange, angleText } from "./joint-pose";

/** スライダーの刻み [deg] */
const STEP_DEG = 1;
const toDeg = (rad: number) => (rad * 180) / Math.PI;
const toRad = (deg: number) => (deg * Math.PI) / 180;

/** 選んだ部品の関節の角度を変えて 3D で見る欄（表示だけで、設計は変えない） */
export function JointAngleControls({
  joint,
  angle,
  onChange,
}: {
  joint: JointMotionView;
  /** 見せている角度 [rad]（書かれた姿勢が 0） */
  angle: number;
  onChange: (angle: number) => void;
}) {
  const L = useT().systems.layout3d.joint;
  const id = useId();
  const [min, max] = angleRange(joint);
  const fixed = joint.fixed_angle;
  return (
    <DetailSection
      title={L.title}
      right={
        <output htmlFor={id} className="text-ink-2 text-xs">
          {angleText(angle)}
        </output>
      }
    >
      <RangeInput
        id={id}
        aria-label={L.angle}
        aria-valuetext={angleText(angle)}
        min={toDeg(min)}
        max={toDeg(max)}
        step={STEP_DEG}
        value={toDeg(angle)}
        onChange={(deg) => onChange(toRad(deg))}
        className="w-full"
      />
      <p className="flex justify-between text-ink-3 text-xs">
        <span>{angleText(min)}</span>
        <span>{angleText(max)}</span>
      </p>
      <div className="flex flex-wrap gap-1">
        <Button size="sm" variant="outline" disabled={angle === 0} onClick={() => onChange(0)}>
          {L.written}
        </Button>
        {fixed !== undefined && fixed !== 0 && (
          <Button
            size="sm"
            variant="outline"
            disabled={angle === fixed}
            onClick={() => onChange(fixed)}
          >
            {L.fixed(angleText(fixed))}
          </Button>
        )}
      </div>
      <p className="text-ink-3 text-xs">{L.hint}</p>
    </DetailSection>
  );
}

/** 3D に重ねる知らせ: 関節を動かして見せている間は、配置を動かせないことと、書かれた姿勢へ戻すボタン */
export function JointPoseNotice({
  angles,
  onReset,
}: {
  /** 0 でない角度 [rad] */
  angles: readonly (readonly [string, number])[];
  onReset: () => void;
}) {
  const L = useT().systems.layout3d.joint;
  return (
    <div
      role="status"
      className="absolute bottom-3 left-3 max-w-[calc(100%-1.5rem)] space-y-1 rounded-control bg-panel/90 px-2 py-1 text-ink-2 text-xs"
    >
      <p>{L.shown(angles.map(([id, angle]) => `${id} ${angleText(angle)}`).join(", "))}</p>
      <Button size="sm" variant="outline" onClick={onReset}>
        {L.reset}
      </Button>
    </div>
  );
}
