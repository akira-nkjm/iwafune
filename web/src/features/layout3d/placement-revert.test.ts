import { Quaternion, Vector3 } from "three";
import { describe, expect, it } from "vitest";
import { restoreIfUnmoved } from "./placement-revert";

const pose = (x: number) => ({ p: new Vector3(x, 0, 0), q: new Quaternion() });
const mesh = (x: number) => ({ position: new Vector3(x, 0, 0), quaternion: new Quaternion() });

describe("配置の保存に失敗したときの mesh の戻し", () => {
  it("失敗した移動先のままなら、掴む前の姿勢へ戻す（次の操作が失敗した位置を保存しない）", () => {
    const target = mesh(5);
    restoreIfUnmoved(target, pose(5), pose(1));
    expect(target.position.x).toBe(1);
  });

  it("その後にまた動かしていたら、後の操作を巻き戻さない", () => {
    const target = mesh(7);
    restoreIfUnmoved(target, pose(5), pose(1));
    expect(target.position.x).toBe(7);
  });
});
