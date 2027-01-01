import type { Quaternion, Vector3 } from "three";

/** mesh の姿勢（位置と回転） */
interface Pose {
  p: Vector3;
  q: Quaternion;
}

/**
 * mesh が動かした先（`placed`）のままなら、`to` の姿勢へ戻す。保存が弾かれたとき（`to` は掴む前の姿勢）と、保存の
 * 読み直しが届く前に元に戻したとき（`to` は保存済みの姿勢）に使う。mesh の姿勢は props の再適用では戻らないので、
 * 戻さないと画面と保存データがずれ、次の操作がずれた位置を書いてしまう。
 * それまでの間にまた動かしていたら（姿勢が `placed` と違えば）、後の操作を巻き戻さない。
 */
export function restoreIfUnmoved(
  target: { position: Vector3; quaternion: Quaternion },
  placed: Pose,
  to: Pose,
): void {
  if (!target.position.equals(placed.p) || !target.quaternion.equals(placed.q)) return;
  target.position.copy(to.p);
  target.quaternion.copy(to.q);
}

/**
 * `restoreIfUnmoved` に、世代の確かめを足したもの。`current` は部品の今の世代を返す（{@link PoseEpochs.of}。形態を替えたとき・
 * その部品の保存済みの姿勢が更新されたときに進む）。要求したときの世代（`requested`）から進んでいたら、その保存の失敗はもう今の表示と関係がない（別の形態の箱は、
 * 姿勢がたまたま同じでも戻してはいけない）ので戻さない。
 */
export function restoreIfCurrent(
  current: () => number,
  requested: number,
  target: { position: Vector3; quaternion: Quaternion },
  failed: Pose,
  from: Pose,
): void {
  if (current() !== requested) return;
  restoreIfUnmoved(target, failed, from);
}

/**
 * 失敗の復元の世代を、部品ごとと形態ごとに持つ。形態（`scope`）が替わると全部品が進み、部品の保存済みの姿勢が
 * 替わるとその部品だけが進む。選択が替わっただけでは進めない（別の部品を選んでも、保存中だった部品の失敗は戻せる）。
 */
export class PoseEpochs {
  private scope: string | null = null;
  private scopeEpoch = 0;
  private readonly poses = new Map<string, string>();
  private readonly epochs = new Map<string, number>();

  /** 今の形態と、各部品の保存済みの姿勢（比べるための文字列）を見て世代を進める */
  observe(scope: string, poses: ReadonlyMap<string, string>): void {
    if (this.scope !== null && this.scope !== scope) this.scopeEpoch += 1;
    this.scope = scope;
    for (const [id, pose] of poses) {
      const old = this.poses.get(id);
      if (old !== undefined && old !== pose) this.epochs.set(id, (this.epochs.get(id) ?? 0) + 1);
      this.poses.set(id, pose);
    }
  }

  /** 部品の今の世代（形態と部品の世代の和。どちらが進んでも変わる） */
  of(id: string): number {
    return this.scopeEpoch + (this.epochs.get(id) ?? 0);
  }
}
