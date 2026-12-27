/** 三角形の網 1 つ（座標は CAD の Z 上、m） */
export interface TriangleMesh {
  name: string;
  positions: readonly number[];
  indices: readonly number[];
}

const FLOAT = 5126;
const UINT = 5125;

/** 網を 1 つの GLB（glTF 2.0）にする。軸は glTF の決まりの Y 上に変える。色と法線は書かない */
export function writeGlb(meshes: readonly TriangleMesh[]): Uint8Array<ArrayBuffer> {
  const length = meshes.reduce((n, m) => n + 4 * (m.positions.length + m.indices.length), 0);
  const bin = new DataView(new ArrayBuffer(length));
  const bufferViews: object[] = [];
  const accessors: object[] = [];
  let at = 0;
  const add = (count: number, accessor: object) => {
    bufferViews.push({ buffer: 0, byteOffset: at, byteLength: 4 * count });
    accessors.push({ bufferView: bufferViews.length - 1, ...accessor });
    return accessors.length - 1;
  };
  const gltfMeshes = meshes.map((m) => {
    const min = [Infinity, Infinity, Infinity];
    const max = [-Infinity, -Infinity, -Infinity];
    const start = at;
    const vertices = new Float32Array(m.positions.length);
    for (let i = 0; i < m.positions.length; i += 3) {
      const [x = 0, y = 0, z = 0] = m.positions.slice(i, i + 3);
      vertices.set([x, z, -y], i);
    }
    vertices.forEach((v, i) => {
      min[i % 3] = Math.min(min[i % 3] ?? v, v);
      max[i % 3] = Math.max(max[i % 3] ?? v, v);
      bin.setFloat32(start + 4 * i, v, true);
    });
    const position = add(vertices.length, {
      componentType: FLOAT,
      count: vertices.length / 3,
      type: "VEC3",
      min,
      max,
    });
    at += 4 * vertices.length;
    m.indices.forEach((v, i) => {
      bin.setUint32(at + 4 * i, v, true);
    });
    const indices = add(m.indices.length, {
      componentType: UINT,
      count: m.indices.length,
      type: "SCALAR",
    });
    at += 4 * m.indices.length;
    return { name: m.name, primitives: [{ attributes: { POSITION: position }, indices }] };
  });
  const json = new TextEncoder().encode(
    JSON.stringify({
      asset: { version: "2.0", generator: "iwafune" },
      scene: 0,
      scenes: [{ nodes: meshes.map((_, i) => i) }],
      nodes: meshes.map((m, i) => ({ name: m.name, mesh: i })),
      meshes: gltfMeshes,
      buffers: [{ byteLength: length }],
      bufferViews,
      accessors,
    }),
  );
  // 塊の長さは 4 の倍数にする（JSON は空白で埋める）
  const jsonLength = 4 * Math.ceil(json.length / 4);
  const out = new Uint8Array(12 + 8 + jsonLength + 8 + length);
  const view = new DataView(out.buffer);
  const header = [0x46546c67, 2, out.length, jsonLength, 0x4e4f534a];
  header.forEach((w, i) => {
    view.setUint32(4 * i, w, true);
  });
  out.fill(0x20, 20, 20 + jsonLength);
  out.set(json, 20);
  view.setUint32(20 + jsonLength, length, true);
  view.setUint32(24 + jsonLength, 0x004e4942, true);
  out.set(new Uint8Array(bin.buffer), 28 + jsonLength);
  return out;
}
