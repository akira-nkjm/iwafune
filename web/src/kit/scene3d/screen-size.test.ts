import { Mesh, PerspectiveCamera, SphereGeometry, Vector3, type WebGLRenderer } from "three";
import { describe, expect, it } from "vitest";
import { lengthPerPixel, screenRadius } from "./screen-size";

const HEIGHT = 500;
const renderer = {
  getSize: (v: { set: (x: number, y: number) => unknown }) => v.set(800, HEIGHT),
} as unknown as WebGLRenderer;

/** 視点の奥行き方向に `distance` だけ離れた記号の、画面の上の半径 [px] */
function radiusOnScreen(px: number, distance: number): number {
  const camera = new PerspectiveCamera(40, 800 / HEIGHT, 0.01, 1e6);
  camera.position.set(0, 0, distance);
  camera.updateMatrixWorld();
  const mesh = new Mesh(new SphereGeometry(1));
  screenRadius(px).call(
    mesh,
    renderer,
    null as never,
    camera,
    null as never,
    null as never,
    null as never,
  );
  const edge = new Vector3(0, 1, 0).applyMatrix4(mesh.matrixWorld).project(camera);
  return (edge.y * HEIGHT) / 2;
}

describe("画面の上で一定の大きさの記号", () => {
  it("視点の遠さによらず、画面の上の半径が同じ", () => {
    for (const distance of [2, 60, 5000]) expect(radiusOnScreen(5, distance)).toBeCloseTo(5, 6);
  });

  it("1 px の長さは、画角 90° なら奥行きの 2 倍を高さで割った値", () => {
    expect(lengthPerPixel({ fov: 90, zoom: 1 }, 10, 100)).toBeCloseTo(0.2, 12);
    expect(lengthPerPixel({ fov: 90, zoom: 2 }, 10, 100)).toBeCloseTo(0.1, 12);
    expect(lengthPerPixel({ fov: 90, zoom: 1 }, 10, 0)).toBe(0);
  });
});
