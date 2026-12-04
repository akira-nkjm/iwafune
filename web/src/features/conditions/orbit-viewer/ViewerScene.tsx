import { Line } from "@react-three/drei";
import { memo, useMemo } from "react";
import { DoubleSide, Quaternion, Vector3 } from "three";
import type { RollRequest } from "@/kit/scene3d/CameraMover";
import { SceneShell } from "@/kit/scene3d/SceneShell";
import type { ZoomRequest } from "@/kit/scene3d/ViewInput3D";
import { useHex } from "@/lib/theme";
import { paletteFor, type Tone } from "@/lib/tone";
import type { SurfaceOverlay } from "./overlay-model";
import { SurfaceFootprint, SurfaceStations } from "./SurfaceOverlays";
import { type EclipseLine, unit, type Vec3 } from "./view-model";

/** 描く区間 1 つ分の軌道（中心天体の半径を 1 とした座標。J2000 の慣性系で、Z が赤道の法線） */
export interface PathLayer {
  index: number;
  tone: Tone;
  points: readonly Vec3[];
  /** 軌道の上の蝕の区間（本影・半影） */
  eclipses: readonly EclipseLine<Vec3>[];
}

export interface ViewerSceneProps {
  layers: readonly PathLayer[];
  /** 軌道の広がり（中心天体の半径に対する最大の距離。場面の大きさを決める） */
  extent: number;
  /** 太陽の向き（単位ベクトル。無ければ描かない）と、その時刻が蝕の中か。回転座標系では組のもう一方の天体の向き */
  sun: { dir: Vec3; inEclipse: boolean } | null;
  /** 衛星の位置（半径を 1 とした座標）と、その区間の色 */
  satellite: { position: Vec3; tone: Tone } | null;
  /** 中心天体のまわりを回る天体の軌跡（回転座標系の輪。半径を 1 とした座標。場面の大きさには入れない） */
  rings?: readonly (readonly Vec3[])[];
  /** 印の位置（回転座標系。半径を 1 とした座標） */
  marks?: readonly Vec3[];
  /** 中心の天体の球の半径（場面の座標。既定は 1 = 中心天体の半径）と、色（あれば塗りつぶし。日心の図の太陽） */
  central?: { radius: number; tone?: Tone };
  /** 中心のほかの天体の位置（日心の図の惑星。場面の座標）。小さな球で描く */
  bodies?: readonly Vec3[];
  /** 球面の格子線を描くか（既定は描く。回転座標系では軸が天体の自転軸でないので描かない） */
  graticule?: boolean;
  surface?: SurfaceOverlay;
  home: number;
  zoom: ZoomRequest | null;
  roll: RollRequest | null;
}

/** 緯線・経線の間隔 [deg] と、円を折れ線にする点の数 */
const GRID_DEG = 30;
const CIRCLE_POINTS = 96;

/** 球面の格子線（緯線と、極から極への経線）。中心天体の半径を 1 とした座標 */
function graticule(): Vec3[][] {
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
const GRATICULE = graticule();

/** 場面の外側（軌道の広がりに対する、太陽の矢印の長さと赤道面の円盤の半径の比） */
const SUN_ARROW_RATIO = 1.3;
const PLANE_RATIO = 1.1;

/**
 * 軌道の 3D 図: 中心天体（球と格子線）・赤道面・描く区間の軌道（蝕の区間は軌道の上に太い帯）・太陽の向き・衛星。
 * 枠（Canvas・照明・視点の操作・ビューキューブ）は `kit/scene3d/SceneShell`（配置のページと同じ）。座標は API のサンプルを
 * 中心天体の半径で割り、地球の球面には API の自転角を適用する。
 */
export function ViewerScene({
  layers,
  extent,
  sun,
  satellite,
  rings = [],
  marks = [],
  graticule = true,
  central = { radius: 1 },
  bodies = [],
  surface,
  home,
  zoom,
  roll,
}: ViewerSceneProps) {
  const { scheme, tone, ui } = useHex();
  const palette = paletteFor(scheme);
  const size = Math.max(extent, 1.5);
  const camera = useMemo(
    () => ({
      position: [size * 2.2, -size * 2.6, size * 1.6] as Vec3,
      near: size * 0.01,
      far: size * 100,
    }),
    [size],
  );
  return (
    <SceneShell
      camera={camera}
      home={home}
      zoom={zoom}
      roll={roll}
      outside={
        <>
          <mesh>
            <circleGeometry args={[size * PLANE_RATIO, 96]} />
            <meshBasicMaterial
              color={ui.ink4}
              transparent
              opacity={0.08}
              depthWrite={false}
              side={DoubleSide}
            />
          </mesh>
          {sun && <SunArrow {...sun} length={size * SUN_ARROW_RATIO} />}
          {rings.map((points, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
            <Line key={i} points={points as Vec3[]} color={ui.ink4} lineWidth={1} dashed />
          ))}
        </>
      }
    >
      <group rotation-z={surface?.rotation ?? 0}>
        <mesh>
          <sphereGeometry args={[0.995 * central.radius, 48, 24]} />
          {central.tone ? (
            <meshBasicMaterial color={tone[central.tone]} />
          ) : (
            <meshStandardMaterial color={palette.sunken} roughness={1} />
          )}
        </mesh>
        {graticule &&
          GRATICULE.map((points, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: 固定の格子線
            <Line key={i} points={points} color={ui.ink4} lineWidth={1} />
          ))}
      </group>
      {surface && <SurfaceStations surface={surface} satellite={satellite?.position} />}
      {satellite &&
        surface?.footprints.map((f) => (
          <SurfaceFootprint
            key={f.id}
            radius={f.radius}
            satellite={satellite.position}
            color={f.tone}
          />
        ))}
      {bodies.map((position, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
        <mesh key={i} position={position}>
          <sphereGeometry args={[size * 0.02, 16, 12]} />
          <meshBasicMaterial color={ui.ink3} />
        </mesh>
      ))}
      {marks.map((position, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
        <mesh key={i} position={position}>
          <octahedronGeometry args={[size * 0.025]} />
          <meshBasicMaterial color={ui.ink} />
        </mesh>
      ))}
      {layers.map((l) => (
        <PathLines key={l.index} layer={l} ink={ui.ink} ink3={ui.ink3} color={tone[l.tone]} />
      ))}
      {satellite && (
        <mesh position={satellite.position}>
          <sphereGeometry args={[size * 0.03, 16, 12]} />
          <meshBasicMaterial color={tone[satellite.tone]} />
        </mesh>
      )}
    </SceneShell>
  );
}

/** 区間の軌道の線と、蝕の区間の帯（本影は濃く、半影は淡く）。時刻が進んでも作り直さないよう memo にする */
const PathLines = memo(function PathLines({
  layer,
  color,
  ink,
  ink3,
}: {
  layer: PathLayer;
  color: string;
  ink: string;
  ink3: string;
}) {
  return (
    <>
      {layer.eclipses.map((e, i) => (
        <Line
          // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
          key={i}
          points={e.points}
          color={e.kind === "umbra" ? ink : ink3}
          lineWidth={e.kind === "umbra" ? 7 : 6}
          transparent
          opacity={e.kind === "umbra" ? 0.55 : 0.3}
          depthWrite={false}
        />
      ))}
      <Line points={layer.points} color={color} lineWidth={2} />
    </>
  );
});

/** 太陽の向き: 原点から太陽の向きへ線と矢じり。蝕の間は薄い灰色にする */
function SunArrow({ dir, inEclipse, length }: { dir: Vec3; inEclipse: boolean; length: number }) {
  const { tone } = useHex();
  const [x, y, z] = unit(dir) ?? [0, 0, 1];
  const tip = useMemo<Vec3>(() => [x * length, y * length, z * length], [x, y, z, length]);
  const quaternion = useMemo(
    // 円錐の先（three の +Y）を太陽の向きへ回す
    () => new Quaternion().setFromUnitVectors(new Vector3(0, 1, 0), new Vector3(x, y, z)),
    [x, y, z],
  );
  const color = inEclipse ? tone.gray : tone.gold;
  const head = length * 0.06;
  return (
    <group>
      <Line points={[[0, 0, 0], tip]} color={color} lineWidth={2} />
      <mesh position={tip} quaternion={quaternion}>
        <coneGeometry args={[head * 0.5, head, 16]} />
        <meshBasicMaterial color={color} />
      </mesh>
    </group>
  );
}
