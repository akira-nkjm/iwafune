import { type BufferGeometry, Vector3 } from "three";
import { describe, expect, it } from "vitest";
import type { DesignView, PartRow } from "@/api/types";
import { bodyAt, fixture } from "@/test/fixture";
import { boxGlb } from "@/test/glb";
import {
  extentOf,
  type PartShapeFile,
  parseShapeFile,
  placeShape,
  shapeFilesOf,
  sizeMismatch,
} from "./shape-file";

const round = (v: readonly number[]) => v.map((x) => Math.round(x * 1e6) / 1e6 + 0);
const center = (g: BufferGeometry) => {
  g.computeBoundingBox();
  return round(g.boundingBox!.getCenter(new Vector3()).toArray());
};
const at = (over: Partial<PartShapeFile> = {}): PartShapeFile => ({
  part: "STT",
  file: "stt.glb",
  rotation: [0, 0, 0],
  offset: [0, 0, 0],
  size: null,
  ...over,
});
const parse = (bytes: Uint8Array<ArrayBuffer>) => parseShapeFile(bytes.buffer);
/** 面の向きを含む体積（外向きなら正） */
const volume = (g: BufferGeometry) => {
  const p = g.getAttribute("position");
  const [a, b, c] = [new Vector3(), new Vector3(), new Vector3()];
  let sum = 0;
  for (let i = 0; i < p.count; i += 3) {
    a.fromBufferAttribute(p, i);
    b.fromBufferAttribute(p, i + 1);
    c.fromBufferAttribute(p, i + 2);
    sum += a.dot(b.cross(c)) / 6;
  }
  return sum;
};

describe("形状ファイルの読み込み", () => {
  it("glTF の Y 上の軸を Z 上に戻し、外接箱の中心を原点に置く", async () => {
    const g = await parse(
      boxGlb([0.1, 0.3, 0.2], (json) => {
        json.nodes = [{ mesh: 0, translation: [1, 2, 3] }];
      }),
    );
    expect(round(extentOf(g))).toEqual([0.1, 0.2, 0.3]);
    expect(center(g)).toEqual([0, 0, 0]);
  });

  it("複数の配置をまとめ、鏡映の配置でも面を外に向ける", async () => {
    const g = await parse(
      boxGlb([0.1, 0.1, 0.1], (json) => {
        json.scenes = [{ nodes: [0, 1] }];
        json.nodes = [{ mesh: 0 }, { mesh: 0, translation: [0.4, 0, 0], scale: [-1, 1, 1] }];
      }),
    );
    expect(g.getAttribute("position").count).toBe(72);
    expect(round(extentOf(g))).toEqual([0.5, 0.1, 0.1]);
    expect(volume(g)).toBeCloseTo(0.002, 9);
  });

  it("面が無いファイルと、ほかのファイルを参照するファイルは理由つきで断る", async () => {
    await expect(
      parse(
        boxGlb([1, 1, 1], (json) => {
          json.nodes = [{}];
        }),
      ),
    ).rejects.toMatchObject({ reason: "empty" });
    await expect(
      parse(
        boxGlb([1, 1, 1], (json) => {
          json.buffers = [{ byteLength: 168, uri: "https://example.com/a.bin" }];
        }),
      ),
    ).rejects.toMatchObject({ reason: "external" });
  });
});

describe("部品への合わせ方", () => {
  it("x、y、z の順に回し、中心をずれの位置に置く。元の形は変えない", async () => {
    const shape = await parse(boxGlb([0.1, 0.3, 0.2]));
    const quarter = Math.PI / 2;
    // [x, y, z] = [0.1, 0.2, 0.3] を x で回すと [0.1, 0.3, 0.2]、続けて z で回すと [0.3, 0.1, 0.2]
    const g = placeShape(shape, at({ rotation: [quarter, 0, quarter], offset: [0, 0, 0.05] }));
    expect(round(extentOf(g))).toEqual([0.3, 0.1, 0.2]);
    expect(center(g)).toEqual([0, 0, 0.05]);
    expect(round(extentOf(shape))).toEqual([0.1, 0.2, 0.3]);
  });

  it("size と大きく違うときだけ食い違いとする", () => {
    expect(sizeMismatch([0.1, 0.2, 0.3], [0.1, 0.2, 0.33])).toBe(false);
    expect(sizeMismatch([0.1, 0.2, 0.3], [100, 200, 300])).toBe(true);
    expect(sizeMismatch([0.1, 0.2, 0.3], [0.1, 0.3, 0.2])).toBe(true);
  });

  it("置かれていて、名前の書かれた部品だけを読む", () => {
    const base = fixture.parts[0]!;
    const value = (v: unknown) => ({ value: v }) as unknown as PartRow["values"][string];
    const part = (id: string, body: PartRow["body"], values: PartRow["values"]): PartRow => ({
      ...base,
      id,
      body,
      values,
    });
    const file = value({ type: "text", value: "stt.glb" });
    const design: DesignView = {
      ...fixture,
      parts: [
        part("A", bodyAt([0, 0, 0], [1, 0, 0, 0]), {
          shape_file: file,
          shape_file_offset: value({ type: "vector", si: [0, 0, 0.01] }),
        }),
        part("NO_POSE", null, { shape_file: file }),
        part("NO_FILE", bodyAt([0, 0, 0], [1, 0, 0, 0]), {}),
      ],
    };
    expect(shapeFilesOf(design)).toEqual([at({ part: "A", offset: [0, 0, 0.01] })]);
  });
});
