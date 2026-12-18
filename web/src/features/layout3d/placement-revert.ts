import type { Quaternion, Vector3 } from "three";

/** mesh の姿勢（位置と回転） */
interface Pose {
  p: Vector3;
  q: Quaternion;
}

/**
 * 配置の保存が弾かれたとき、mesh を掴む前の姿勢へ戻す。mesh の姿勢は props の再適用では戻らないので、
 * 戻さないと画面と保存データがずれ、次の操作が失敗した位置を書いてしまう。
 * 失敗が分かるまでの間にまた動かしていたら（姿勢が失敗した移動先と違えば）、後の操作を巻き戻さない。
 */
export function restoreIfUnmoved(
  target: { position: Vector3; quaternion: Quaternion },
  failed: Pose,
  from: Pose,
): void {
  if (!target.position.equals(failed.p) || !target.quaternion.equals(failed.q)) return;
  target.position.copy(from.p);
  target.quaternion.copy(from.q);
}

/**
 * `restoreIfUnmoved` に、世代の確かめを足したもの。`epoch` は形態を替えたとき・保存済みの姿勢が更新されたときに進める。
 * 要求したときの世代（`requested`）から進んでいたら、その保存の失敗はもう今の表示と関係がない（別の形態の箱は、
 * 姿勢がたまたま同じでも戻してはいけない）ので戻さない。
 */
export function restoreIfCurrent(
  epoch: { current: number },
  requested: number,
  target: { position: Vector3; quaternion: Quaternion },
  failed: Pose,
  from: Pose,
): void {
  if (epoch.current !== requested) return;
  restoreIfUnmoved(target, failed, from);
}
