import { BoxGeometry, type BufferGeometry, Group, InstancedMesh, Matrix4, Vector3 } from "three";
import { type GLTF, GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { describe, expect, it, vi } from "vitest";
import type { DesignView, PartRow } from "@/api/types";
import { bodyAt, fixture } from "@/test/fixture";
import { boxGlb } from "@/test/glb";
import { MAX_TRIANGLES } from "./limits";
import {
  boundsKey,
  extentOf,
  type PartShapeFile,
  parseShapeFile,
  placeShape,
  shapeFilesOf,
  sizeMismatch,
} from "./shape-file";
import { resolveShapes } from "./use-shape-files";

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
/** GLB の後ろに JSON のチャンクをもう 1 つ足す */
const appendJson = (glb: Uint8Array<ArrayBuffer>, json: object) => {
  const text = JSON.stringify(json);
  const body = new TextEncoder().encode(text.padEnd(Math.ceil(text.length / 4) * 4));
  const out = new Uint8Array(glb.length + 8 + body.length);
  out.set(glb);
  out.set(new Uint8Array(new Uint32Array([body.length, 0x4e4f534a]).buffer), glb.length);
  out.set(body, glb.length + 8);
  new DataView(out.buffer).setUint32(8, out.length, true);
  return out;
};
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

it("範囲の印は、置き方が替わると変わり、読み直しただけでは変わらない", async () => {
  const key = async (over: Partial<PartShapeFile> = {}) =>
    boundsKey(new Map([["STT", placeShape(await parse(boxGlb([0.1, 0.2, 0.3])), at(over))]]));
  const first = await key();
  expect(await key()).toBe(first);
  expect(await key({ offset: [1, 0, 0] })).not.toBe(first);
  expect(await key({ rotation: [Math.PI / 2, 0, 0] })).not.toBe(first);
  expect(boundsKey(new Map())).not.toBe(first);
});

describe("形状ファイルの読み込み", () => {
  const count = 3 * MAX_TRIANGLES + 1;
  const withAccessors = (...accessors: object[]) =>
    boxGlb([1, 1, 1], (json) => {
      json.accessors = accessors;
    });
  it.each([
    ["中身を持たない", withAccessors({ count })],
    ["負の数で打ち消した", withAccessors({ count }, { count: -count })],
    ["一部だけを書き換える", withAccessors({ bufferView: 0, sparse: {}, count })],
    ["あとの JSON のチャンクにある", appendJson(boxGlb([1, 1, 1]), { accessors: [{ count }] })],
  ])("%s巨大な並びは、メモリを確保する前に断る", async (_, huge) => {
    const load = vi.spyOn(GLTFLoader.prototype, "parseAsync");
    await expect(parse(huge)).rejects.toMatchObject({ reason: "too_fine" });
    expect(load).not.toHaveBeenCalled();
    load.mockRestore();
  });

  it("配置の数が上限を超えるファイルは、行列を作る前に断る", async () => {
    const load = vi.spyOn(GLTFLoader.prototype, "parseAsync");
    const many = new InstancedMesh(new BoxGeometry(1, 1, 1), undefined, 0);
    many.count = MAX_TRIANGLES;
    const matrix = vi.spyOn(many, "getMatrixAt");
    load.mockResolvedValue({ scene: new Group().add(many) } as unknown as GLTF);
    await expect(parseShapeFile(new ArrayBuffer(0))).rejects.toMatchObject({ reason: "too_fine" });
    expect(matrix).not.toHaveBeenCalled();
    load.mockRestore();
  });

  it("面を繰り返す配置は、配置ごとに面を置く", async () => {
    const load = vi.spyOn(GLTFLoader.prototype, "parseAsync");
    const pair = new InstancedMesh(new BoxGeometry(0.1, 0.1, 0.1), undefined, 2);
    pair.setMatrixAt(0, new Matrix4());
    pair.setMatrixAt(1, new Matrix4().makeTranslation(0.4, 0, 0));
    load.mockResolvedValue({ scene: new Group().add(pair) } as unknown as GLTF);
    const g = await parseShapeFile(new ArrayBuffer(0));
    expect(round(extentOf(g))).toEqual([0.5, 0.1, 0.1]);
    expect(volume(g)).toBeCloseTo(0.002, 9);
    load.mockRestore();
  });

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

describe("部品に置く形状", () => {
  const box = (x: number) => new BoxGeometry(x, 0.1, 0.1);
  const part = (part: string, file: string) => at({ part, file, size: [0.1, 0.1, 0.1] });

  it("大きさが合う形だけを描き、合わない形は箱のままにして知らせる", () => {
    const { shapes, notices } = resolveShapes(
      [part("A", "a.glb"), part("B", "b.glb")],
      ["a.glb", "b.glb"],
      { data: [box(0.1), box(0.2)], errors: [null, null] },
    );
    expect([...shapes.keys()]).toEqual(["A"]);
    expect(notices).toMatchObject([{ kind: "size", part: "B", file: "b.glb" }]);
  });

  it("読み直しに失敗したファイルは、前に読めた形を描かない", () => {
    const error = new Error("gone");
    const { shapes, notices } = resolveShapes([part("A", "a.glb")], ["a.glb"], {
      data: [box(0.1)],
      errors: [error],
    });
    expect(shapes.size).toBe(0);
    expect(notices).toEqual([{ kind: "failed", file: "a.glb", error }]);
  });
});
