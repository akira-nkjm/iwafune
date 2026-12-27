import type { Vec3 } from "./view-model";

/** 緯線・経線の間隔 [deg] と、円を折れ線にする点の数 */
const GRID_DEG = 30;
const CIRCLE_POINTS = 96;

/** 半径 1 の球面の格子線 */
function unitGraticule(): Vec3[][] {
  const lines: Vec3[][] = [];
  const turn = (i: number) => (i / CIRCLE_POINTS) * 2 * Math.PI;
  for (let lat = -60; lat <= 60; lat += GRID_DEG) {
    const phi = (lat * Math.PI) / 180;
    lines.push(
      Array.from(
        { length: CIRCLE_POINTS + 1 },
        (_, i): Vec3 => [
          Math.cos(phi) * Math.cos(turn(i)),
          Math.cos(phi) * Math.sin(turn(i)),
          Math.sin(phi),
        ],
      ),
    );
  }
  for (let lon = 0; lon < 180; lon += GRID_DEG) {
    const lam = (lon * Math.PI) / 180;
    lines.push(
      Array.from(
        { length: CIRCLE_POINTS + 1 },
        (_, i): Vec3 => [
          Math.cos(turn(i)) * Math.cos(lam),
          Math.cos(turn(i)) * Math.sin(lam),
          Math.sin(turn(i)),
        ],
      ),
    );
  }
  return lines;
}

const cache = new Map<number, Vec3[][]>();

/**
 * 球面の格子線（緯線と、極から極への経線）。座標は中心天体の半径 `radius` の球面の上（場面の座標。中心天体の半径で割った単位なら 1）。
 * 球は `0.995 * radius` で描くので、線は球の面に載る。半径ごとに使い回す
 */
export function graticuleLines(radius = 1): Vec3[][] {
  const hit = cache.get(radius);
  if (hit) return hit;
  const lines = unitGraticule().map((line) =>
    line.map(([x, y, z]): Vec3 => [x * radius, y * radius, z * radius]),
  );
  cache.set(radius, lines);
  return lines;
}

/**
 * 海岸線（経度・緯度 [deg] の折れ線）を、半径 1 の球面の上の線分の並び（始点・終点の組を続けたもの）にする。
 * 1 つの線としてまとめて描くため（折れ線ごとに描くと、描画の呼び出しが百を超える）。
 */
export function coastSegments(lines: readonly (readonly (readonly [number, number])[])[]): Vec3[] {
  const rad = Math.PI / 180;
  return lines.flatMap((line) => {
    const pts = line.map(
      ([lon, lat]): Vec3 => [
        Math.cos(lat * rad) * Math.cos(lon * rad),
        Math.cos(lat * rad) * Math.sin(lon * rad),
        Math.sin(lat * rad),
      ],
    );
    return pts.flatMap((p, i) => {
      const next = pts[i + 1];
      return next ? [p, next] : [];
    });
  });
}
