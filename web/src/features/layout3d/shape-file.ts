import {
  Box3,
  BufferAttribute,
  BufferGeometry,
  Euler,
  type InstancedMesh,
  LoadingManager,
  Matrix4,
  type Mesh,
  type Object3D,
  Quaternion,
  Vector3,
} from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import type { DesignView, PartRow, ValueData } from "@/api/types";
import type { V3 } from "@/kit/scene3d/types";
import { MAX_TRIANGLES } from "./limits";
import type { StepFailure } from "./step/convert";

/** 部品の形状ファイル（属性 `shape_file`・`shape_file_rotation`・`shape_file_offset`）。3D の表示だけに使う */
export interface PartShapeFile {
  part: string;
  /** `shapes/` の中の名前 */
  file: string;
  /** 部品の x、y、z 軸のまわりに、この順で回す角度 [rad] */
  rotation: V3;
  /** 外接箱の中心の、部品の中心からのずれ [m] */
  offset: V3;
  /** 部品の `size` [m]（大きさの食い違いを見るため。無ければ null） */
  size: V3 | null;
}

/** `size` とこの倍率を超えて違えば知らせる（突起の分は許し、単位や向きの取り違えを見つける） */
export const SIZE_RATIO_LIMIT = 1.25;

/** 形状ファイルを描けない・取り込めない理由（画面の文は i18n が決める） */
export class ShapeFileError extends Error {
  readonly reason: StepFailure | "external" | "converter";
  constructor(reason: ShapeFileError["reason"]) {
    super(reason);
    this.name = "ShapeFileError";
    this.reason = reason;
  }
}

/** 形状ファイルを持つ、置かれた部品 */
export function shapeFilesOf(design: DesignView): PartShapeFile[] {
  return design.parts.flatMap((p) => {
    const file = dataOf(p, "shape_file");
    if (!p.body || file?.type !== "text" || file.value === "") return [];
    return [
      {
        part: p.id,
        file: file.value,
        rotation: vectorOf(p, "shape_file_rotation") ?? [0, 0, 0],
        offset: vectorOf(p, "shape_file_offset") ?? [0, 0, 0],
        size: vectorOf(p, "size"),
      },
    ];
  });
}

function dataOf(p: PartRow, attr: string): ValueData | null {
  return p.values[attr]?.value ?? null;
}

function vectorOf(p: PartRow, attr: string): V3 | null {
  const v = dataOf(p, attr);
  return v?.type === "vector" ? v.si : null;
}

/**
 * GLB を 1 つのジオメトリにする。軸は glTF の Y 上から CAD の Z 上へ戻し、外接箱の中心を原点に置く。
 * 色・画像・動きは使わない（部品の色で描く）。ファイルの外への参照は読みに行かず、エラーにする。
 */
export async function parseShapeFile(bytes: ArrayBuffer): Promise<BufferGeometry> {
  refuseHugeAccessors(bytes);
  const manager = new LoadingManager();
  manager.setURLModifier((url) => {
    if (url.startsWith("blob:") || url.startsWith("data:")) return url;
    throw new ShapeFileError("external");
  });
  const { scene } = await new GLTFLoader(manager).parseAsync(bytes, "");
  scene.rotation.x = Math.PI / 2;
  scene.updateMatrixWorld(true);
  const geometry = mergeMeshes(scene);
  geometry.center();
  return geometry;
}

/**
 * 中身を持たないアクセサ（`bufferView` が無い。値はすべて 0 とみなされる）と、一部だけを書き換えるアクセサ（`sparse`）は、
 * 読み込むと `count` の分だけメモリを新しく確保する。小さなファイルでいくらでも大きくできるので、読み込む前に数の合計を
 * 確かめる（ほかのアクセサは、ファイルの中身をそのまま使う）。
 */
function refuseHugeAccessors(glb: ArrayBuffer): void {
  for (const json of jsonChunks(glb)) {
    const { accessors = [] } = JSON.parse(json) as {
      accessors?: { bufferView?: number; sparse?: unknown; count: number }[];
    };
    const total = accessors
      .filter((a) => a.bufferView === undefined || a.sparse !== undefined)
      // 負の数でほかの数を打ち消させない
      .reduce((n, a) => n + Math.max(0, a.count), 0);
    if (total > 3 * MAX_TRIANGLES) throw new ShapeFileError("too_fine");
  }
}

/** GLB の JSON のチャンクの中身（正しいファイルには 1 つだけ。複数あれば、どれが読まれてもよいようにすべて） */
function jsonChunks(glb: ArrayBuffer): string[] {
  const JSON_CHUNK = 0x4e4f534a;
  const view = new DataView(glb);
  const found: string[] = [];
  // 全体の見出し 12 バイトのあとに、チャンク（長さ・種類・中身）が続く
  for (let at = 12; at + 8 <= glb.byteLength; ) {
    const body = new Uint8Array(glb, at + 8).subarray(0, view.getUint32(at, true));
    if (view.getUint32(at + 4, true) === JSON_CHUNK) found.push(new TextDecoder().decode(body));
    at += 8 + body.length;
  }
  return found;
}

/** すべての面を、場面の座標の三角形の並び（頂点を共有しない）に集める */
function mergeMeshes(scene: Object3D): BufferGeometry {
  const meshes: Mesh[] = [];
  scene.traverse((o) => {
    if ((o as Mesh).isMesh) meshes.push(o as Mesh);
  });
  const instances = (m: Mesh) =>
    (m as InstancedMesh).isInstancedMesh ? (m as InstancedMesh).count : 1;
  const corners = (g: BufferGeometry) =>
    3 * Math.floor((g.index?.count ?? g.getAttribute("position")?.count ?? 0) / 3);
  // 上限は、配置ごとの行列を作る前に確かめる（1 つの面を何百万も並べたファイルで、メモリを使い切らないため）
  const total = meshes.reduce((n, m) => n + instances(m) * corners(m.geometry), 0);
  if (total === 0) throw new ShapeFileError("empty");
  if (total / 3 > MAX_TRIANGLES) throw new ShapeFileError("too_fine");

  const pieces = meshes
    // 面の無いものは、配置の数だけ行列を作る前に外す（上の数には入らない）
    .filter((m) => corners(m.geometry) > 0)
    .flatMap((mesh) =>
      Array.from({ length: instances(mesh) }, (_, i) => {
        const matrix = mesh.matrixWorld.clone();
        if ((mesh as InstancedMesh).isInstancedMesh) {
          const local = new Matrix4();
          (mesh as InstancedMesh).getMatrixAt(i, local);
          matrix.multiply(local);
        }
        return { geometry: mesh.geometry, matrix };
      }),
    );
  const positions = new Float32Array(total * 3);
  const v = new Vector3();
  let at = 0;
  for (const { geometry, matrix } of pieces) {
    const source = geometry.getAttribute("position");
    // 鏡映を含む配置では、面の表裏が逆にならないよう頂点の順を入れ替える
    const order = matrix.determinant() < 0 ? [0, 2, 1] : [0, 1, 2];
    for (let i = 0; i < corners(geometry); i += 3) {
      for (const k of order) {
        const index = geometry.index ? geometry.index.getX(i + k) : i + k;
        v.fromBufferAttribute(source, index).applyMatrix4(matrix).toArray(positions, at);
        at += 3;
      }
    }
  }
  const out = new BufferGeometry();
  out.setAttribute("position", new BufferAttribute(positions, 3));
  out.computeVertexNormals();
  return out;
}

/** 部品座標に置いた形状（回してから、ずれの分だけ動かす。外接箱の中心がずれの位置に来る） */
export function placeShape(shape: BufferGeometry, p: PartShapeFile): BufferGeometry {
  // x、y、z の順に固定の軸で回す = Rz·Ry·Rx
  const q = new Quaternion().setFromEuler(new Euler(...p.rotation, "ZYX"));
  const placed = shape.clone().applyQuaternion(q).center();
  return placed.translate(...p.offset);
}

/** 形状の外接箱の辺 [m] */
export function extentOf(geometry: BufferGeometry): V3 {
  if (!geometry.boundingBox) geometry.computeBoundingBox();
  const s = (geometry.boundingBox ?? new Box3()).getSize(new Vector3());
  return [s.x, s.y, s.z];
}

/** 形状が占める範囲の印（部品ごとの外接箱）。描く部品、ファイル、置き方のどれかが替わって、範囲が替わると変わる */
export function boundsKey(shapes: ReadonlyMap<string, BufferGeometry>): string {
  return [...shapes]
    .map(([part, geometry]) => {
      if (!geometry.boundingBox) geometry.computeBoundingBox();
      const { min, max } = geometry.boundingBox ?? new Box3();
      return [part, ...min.toArray(), ...max.toArray()].join(" ");
    })
    .sort()
    .join("\n");
}

/** 形状の大きさが `size` と大きく違うか（辺のどれかが `SIZE_RATIO_LIMIT` 倍を超えて違う） */
export function sizeMismatch(extent: V3, size: V3): boolean {
  return extent.some((e, i) => {
    const s = size[i] ?? 0;
    return Math.max(e, s) > SIZE_RATIO_LIMIT * Math.min(e, s);
  });
}
