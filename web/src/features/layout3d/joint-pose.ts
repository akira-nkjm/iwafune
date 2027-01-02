import { Quaternion, Vector3 } from "three";
import type { JointMotionView, PartRow } from "@/api/types";
import type { Box3D } from "./scene";

/** 関節を持つ部品の ID → 見せる角度 [rad]（書かれた姿勢が 0。無い関節は 0） */
export type JointAngles = ReadonlyMap<string, number>;

/** 範囲の無い関節をスライダーで動かす幅 [rad]（1 周） */
const FREE_RANGE: readonly [number, number] = [-Math.PI, Math.PI];

/** スライダーで動かす範囲 [rad]: 書かれた可動範囲（無ければ 1 周） */
export const angleRange = (joint: JointMotionView): readonly [number, number] =>
  joint.range ?? FREE_RANGE;

/** 角度 [rad] → 画面の文字列（度。小数は 1 桁まで） */
export const angleText = (rad: number): string => {
  // `+ 0` で -0 を 0 にする
  return `${Math.round(((rad * 180) / Math.PI) * 10) / 10 + 0}°`;
};

/** 0 でない角度だけ（関節の無くなった部品の角度は捨てる。部品の並びの順） */
export function activeAngles(parts: readonly PartRow[], angles: JointAngles): [string, number][] {
  return parts.flatMap((p) => {
    const angle = p.joint_motion ? (angles.get(p.id) ?? 0) : 0;
    return angle === 0 ? [] : [[p.id, angle] as [string, number]];
  });
}

/**
 * 関節を `angles` の角度へ回した箱（描画のためだけ。設計は変えない）。支点・軸・どの関節が部品を動かすかは API の値
 * （`PartRow.joint_motion`・`moved_by`）で、書かれた姿勢の機体座標で与えられるので、近い関節から順に回せば親の回転が子に重なる。
 */
export function posedBoxes(
  boxes: Box3D[],
  parts: readonly PartRow[],
  angles: JointAngles,
): Box3D[] {
  const active = new Map(activeAngles(parts, angles));
  if (active.size === 0) return boxes;
  const byId = new Map(parts.map((p) => [p.id, p]));
  return boxes.map((box) => {
    const moving = (byId.get(box.id)?.moved_by ?? []).filter((id) => active.has(id));
    if (moving.length === 0) return box;
    const position = new Vector3(...box.position);
    const [w, x, y, z] = box.orientation;
    const orientation = new Quaternion(x, y, z, w);
    for (const id of moving) {
      const joint = byId.get(id)?.joint_motion;
      if (!joint) continue;
      const pivot = new Vector3(...joint.pivot);
      const turn = new Quaternion().setFromAxisAngle(
        new Vector3(...joint.axis),
        active.get(id) ?? 0,
      );
      position.sub(pivot).applyQuaternion(turn).add(pivot);
      orientation.premultiply(turn);
    }
    return {
      ...box,
      position: [position.x, position.y, position.z],
      orientation: [orientation.w, orientation.x, orientation.y, orientation.z],
    };
  });
}
