import { BufferAttribute, BufferGeometry } from "three";
import type { SurfaceMesh } from "@/api/types";
import { fieldRgb } from "./field-color";
import { nodeColors, quadColors, quadTriangleIndices, triangleIndices } from "./surface-mesh";

/** 場の値 → 頂点の色（四角形ごとは頂点を分けて 1 枚 1 色、節点ごとは節点の色） */
function colorsOf(values: readonly number[], cell: boolean): Float32Array {
  return cell ? quadColors(values, fieldRgb) : nodeColors(values, fieldRgb);
}

/**
 * 塗る面のジオメトリ（頂点・色・三角形）。`vertices` は呼び手のもので、辺や輪郭のジオメトリと共有することがある
 * （節点ごとのとき）。値が変わっても作り直さず `recolorSurface` で色だけ替える
 * （作り直して `dispose()` すると、共有している位置の GPU バッファまで捨てて、辺が面に追従しなくなる）
 */
export function createSurface(
  vertices: BufferAttribute,
  values: readonly number[],
  cell: boolean,
  mesh: SurfaceMesh,
): BufferGeometry {
  const g = new BufferGeometry();
  g.setAttribute("position", vertices);
  g.setAttribute("color", new BufferAttribute(colorsOf(values, cell), 3));
  g.setIndex(
    new BufferAttribute(cell ? quadTriangleIndices(values.length) : triangleIndices(mesh), 1),
  );
  return g;
}

/** 場の値が変わったとき、色の属性だけを書き替える（位置などは触らない）。値の数が変わったら false（作り直しが要る） */
export function recolorSurface(
  g: BufferGeometry,
  values: readonly number[],
  cell: boolean,
): boolean {
  const color = g.getAttribute("color");
  const next = colorsOf(values, cell);
  if (!(color instanceof BufferAttribute) || color.array.length !== next.length) return false;
  (color.array as Float32Array).set(next);
  color.needsUpdate = true;
  return true;
}
