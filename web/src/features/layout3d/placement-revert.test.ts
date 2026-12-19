import { Quaternion, Vector3 } from "three";
import { describe, expect, it } from "vitest";
import { PoseEpochs, restoreIfCurrent, restoreIfUnmoved } from "./placement-revert";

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

describe("形態や保存済みの姿勢が替わったあとの失敗", () => {
  it("同じ世代（要求から何も替わっていない）の失敗は戻す", () => {
    const target = mesh(5);
    restoreIfCurrent(() => 3, 3, target, pose(5), pose(1));
    expect(target.position.x).toBe(1);
  });

  it("世代が進んでいたら（別の形態を表示した・保存済みの姿勢が更新された）、姿勢が一致しても戻さない", () => {
    const target = mesh(5);
    restoreIfCurrent(() => 4, 3, target, pose(5), pose(1));
    expect(target.position.x).toBe(5);
  });
});

describe("PoseEpochs（部品ごとの世代）", () => {
  it("選択が替わっただけでは世代を進めない（保存中の部品の失敗を戻せる）", () => {
    const e = new PoseEpochs();
    e.observe(
      "",
      new Map([
        ["A", "p1"],
        ["B", "q1"],
      ]),
    );
    const requested = e.of("A");
    // 選択が A から B へ移っても、箱の保存済みの姿勢が同じなら A の世代はそのまま
    e.observe(
      "",
      new Map([
        ["A", "p1"],
        ["B", "q1"],
      ]),
    );
    expect(e.of("A")).toBe(requested);
  });
  it("その部品の保存済みの姿勢が替われば、その部品だけ進む", () => {
    const e = new PoseEpochs();
    e.observe(
      "",
      new Map([
        ["A", "p1"],
        ["B", "q1"],
      ]),
    );
    const [a, b] = [e.of("A"), e.of("B")];
    e.observe(
      "",
      new Map([
        ["A", "p2"],
        ["B", "q1"],
      ]),
    );
    expect(e.of("A")).not.toBe(a);
    expect(e.of("B")).toBe(b);
  });
  it("形態（scope）が替われば全部品が進む", () => {
    const e = new PoseEpochs();
    e.observe("X", new Map([["A", "p1"]]));
    const a = e.of("A");
    e.observe("Y", new Map([["A", "p1"]]));
    expect(e.of("A")).not.toBe(a);
  });
});
