import type { CommandText, JointLaw, JointView } from "@/api/types";

/** 関節の欄に打った文字列（軸・方向・角度・範囲・角速度の上限は `fune part joint` に打つ書き方のまま。読むのは service の `joint_op`） */
export interface JointForm {
  axis: string;
  /** 則（`JointLaw` の綴り。空は未選択） */
  law: string;
  track: string;
  angle: string;
  range: string;
  maxRate: string;
}

/** 太陽か地上局に向ける則（`track` を使う）と一定の角度の則（`angle` を使う）。綴りが変われば型で気づく */
const TRACKING_LAWS: readonly string[] = ["sun_tracking", "station_tracking"] satisfies JointLaw[];
export const FIXED_LAW = "fixed" satisfies JointLaw;

/** 欄の初期値: 今の関節（API が返した書き方）。関節が無ければすべて空 */
export function initialJointForm(joint: JointView | undefined): JointForm {
  return {
    axis: joint?.axis ?? "",
    law: joint?.law ?? "",
    track: joint?.track ?? "",
    angle: joint?.angle ?? "",
    range: joint?.range ?? "",
    maxRate: joint?.max_rate ?? "",
  };
}

export function sameJointForm(a: JointForm, b: JointForm): boolean {
  return (
    a.axis === b.axis &&
    a.law === b.law &&
    a.track === b.track &&
    a.angle === b.angle &&
    a.range === b.range &&
    a.maxRate === b.maxRate
  );
}

/** 則によって使う欄（軸・範囲・角速度の上限はどの則でも使う） */
export function appliesTo(law: string): { track: boolean; angle: boolean } {
  return { track: TRACKING_LAWS.includes(law), angle: law === FIXED_LAW };
}

/**
 * `fune part joint` の引数（`POST /ops/from_command` の `part_joint`）。軸か則が空の間は作らない。
 * 則に関係しない欄（追尾でない則の方向、固定でない則の角度）は送らない（空は CLI で旗を書かないのと同じ）。
 */
export function jointCommand(part: string, form: JointForm): CommandText | null {
  if (!form.axis.trim() || !form.law) return null;
  const uses = appliesTo(form.law);
  return {
    command: "part_joint",
    part,
    axis: form.axis,
    law: form.law,
    track: uses.track ? form.track : null,
    angle: uses.angle ? form.angle : null,
    range: form.range,
    max_rate: form.maxRate,
    remove: false,
  };
}

/** `fune part joint <部品> --rm` */
export function removeJointCommand(part: string): CommandText {
  return { command: "part_joint", part, remove: true };
}
