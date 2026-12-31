/** 3D の場面の記号（衛星・印・天体）を、視点の遠さや場面の広がりによらず、画面の上で一定の大きさにする。 */
import type { Camera, Mesh, PerspectiveCamera, WebGLRenderer } from "three";
import { MathUtils, Vector2, Vector3 } from "three";

/** 視点から奥行き `depth`（場面の長さ）にある面で、画面の 1 px（CSS）に当たる場面の長さ。`height` は画面の高さ [px] */
export function lengthPerPixel(
  camera: Pick<PerspectiveCamera, "fov" | "zoom">,
  depth: number,
  height: number,
): number {
  if (!(height > 0)) return 0;
  return (2 * depth * Math.tan(MathUtils.degToRad(camera.fov) / 2)) / (camera.zoom * height);
}

const size = new Vector2();
const at = new Vector3();

/**
 * 半径 1 の形を、画面の上で半径 `px` にする `onBeforeRender`。描く直前のカメラで決めるので、視点が動いているときも遅れない。
 * 大きさが描く直前に変わるため、使う側は `frustumCulled={false}` にし、全体を収める範囲（`SceneShell` の `children`）には入れない。
 */
export function screenRadius(px: number): Mesh["onBeforeRender"] {
  return function (this: Mesh, renderer: WebGLRenderer, _scene: unknown, camera: Camera) {
    this.getWorldPosition(at).applyMatrix4(camera.matrixWorldInverse);
    const height = renderer.getSize(size).height;
    this.scale.setScalar(px * lengthPerPixel(camera as PerspectiveCamera, -at.z, height));
    this.updateMatrixWorld();
  } as Mesh["onBeforeRender"];
}
