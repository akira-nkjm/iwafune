/** テスト用の GLB（箱 1 つ。辺は glTF の軸 = Y 上で [x, y, z] m）。`json` で glTF の JSON を書き換えられる */
export function boxGlb(
  size: readonly [number, number, number],
  edit: (json: Record<string, unknown>) => void = () => {},
): Uint8Array<ArrayBuffer> {
  const [hx, hy, hz] = size.map((s) => s / 2) as [number, number, number];
  const corners = [-1, 1].flatMap((x) =>
    [-1, 1].flatMap((y) => [-1, 1].map((z) => [x * hx, y * hy, z * hz])),
  );
  // 頂点の番号は x·4 + y·2 + z。外から見て反時計回り
  const faces = [
    [0, 1, 3, 2],
    [4, 6, 7, 5],
    [0, 4, 5, 1],
    [2, 3, 7, 6],
    [0, 2, 6, 4],
    [1, 5, 7, 3],
  ];
  const indices = faces.flatMap(([a, b, c, d]) => [a, b, c, a, c, d]) as number[];
  const bin = new Uint8Array(96 + 72);
  bin.set(new Uint8Array(new Float32Array(corners.flat()).buffer), 0);
  bin.set(new Uint8Array(new Uint16Array(indices).buffer), 96);
  const json: Record<string, unknown> = {
    asset: { version: "2.0" },
    scene: 0,
    scenes: [{ nodes: [0] }],
    nodes: [{ mesh: 0 }],
    meshes: [{ primitives: [{ attributes: { POSITION: 0 }, indices: 1 }] }],
    buffers: [{ byteLength: bin.length }],
    bufferViews: [
      { buffer: 0, byteOffset: 0, byteLength: 96 },
      { buffer: 0, byteOffset: 96, byteLength: 72 },
    ],
    accessors: [
      {
        bufferView: 0,
        componentType: 5126,
        count: 8,
        type: "VEC3",
        min: [-hx, -hy, -hz],
        max: [hx, hy, hz],
      },
      { bufferView: 1, componentType: 5123, count: 36, type: "SCALAR" },
    ],
  };
  edit(json);
  const text = JSON.stringify(json);
  const chunk = new TextEncoder().encode(text.padEnd(Math.ceil(text.length / 4) * 4));
  const out = new Uint8Array(12 + 8 + chunk.length + 8 + bin.length);
  const view = new DataView(out.buffer);
  const words = [0x46546c67, 2, out.length, chunk.length, 0x4e4f534a];
  words.forEach((w, i) => {
    view.setUint32(i * 4, w, true);
  });
  out.set(chunk, 20);
  view.setUint32(20 + chunk.length, bin.length, true);
  view.setUint32(24 + chunk.length, 0x004e4942, true);
  out.set(bin, 28 + chunk.length);
  return out;
}
