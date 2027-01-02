import { Html, Line } from "@react-three/drei";
import { useThree } from "@react-three/fiber";
import { memo, type ReactNode, useMemo } from "react";
import { DoubleSide, Quaternion, Vector3 } from "three";
import { useT } from "@/i18n";
import type { AxisEnds } from "@/kit/scene3d/AxisGizmo";
import type { RollRequest } from "@/kit/scene3d/CameraMover";
import { SceneShell } from "@/kit/scene3d/SceneShell";
import { screenRadius } from "@/kit/scene3d/screen-size";
import type { ZoomRequest } from "@/kit/scene3d/ViewInput3D";
import { useHex } from "@/lib/theme";
import { paletteFor, type Tone } from "@/lib/tone";
import { layerKey, layerOpacity } from "./EquiPlane";
import { type Fit, fittedLayers } from "./fit";
import { graticuleLines } from "./graticule";
import type { SurfaceOverlay } from "./overlay-model";
import { SurfaceFootprint, SurfaceStations } from "./SurfaceOverlays";
import { type EclipseLine, OTHER_SHADOW_TONE, unit, type Vec3 } from "./view-model";

/** 描く区間 1 つ分の軌道（中心天体の半径を 1 とした座標。J2000 の慣性系で、Z が赤道の法線） */
export interface PathLayer {
  index: number;
  tone: Tone;
  points: readonly Vec3[];
  /** 時刻を動かす区間でないので、細く淡く描く */
  muted: boolean;
  /** 「描く期間」の外も含む期間の全体で、細く淡く描く（`muted` と違い、図の縮尺はこれにも合わせる） */
  outside?: boolean;
  /** 軌道の上の蝕の区間（本影・半影） */
  eclipses: readonly EclipseLine<Vec3>[];
}

/** 名前つきの点（印・天体。場面の座標） */
export interface NamedPoint {
  name: string;
  position: Vec3;
  /** 時刻を動かす区間のものでない（`fit` が選んだフェーズのとき、収める範囲に入れない） */
  muted?: boolean;
}

export interface ViewerSceneProps {
  layers: readonly PathLayer[];
  /** 軌道の広がり（中心天体の半径に対する最大の距離。場面の大きさを決める） */
  extent: number;
  /** 太陽の向き（単位ベクトル。無ければ描かない）と、その時刻が蝕の中か。回転座標系では組のもう一方の天体の向き（名前つき） */
  sun: { dir: Vec3; inEclipse: boolean; name?: string } | null;
  /** 衛星の位置（半径を 1 とした座標）と、その区間の色 */
  satellite: { position: Vec3; tone: Tone } | null;
  /** 中心天体のまわりを回る天体の軌跡（回転座標系の輪。半径を 1 とした座標。場面の大きさには入れない） */
  rings?: readonly (readonly Vec3[])[];
  /** 輪も全体を収める範囲に入れるか */
  fitRings?: boolean;
  /** 収める範囲: 時刻を動かす区間だけか、描く区間のすべてか */
  fit?: Fit;
  /** 印（回転座標系・日心の図） */
  marks?: readonly NamedPoint[];
  /** 中心の天体の球の半径（場面の座標。既定は 1 = 中心天体の半径）と、色（あれば塗りつぶし。日心の図の太陽）・名前 */
  central?: { radius: number; tone?: Tone; name?: string };
  /** 中心のほかの天体（日心の図の惑星）。画面の上で一定の大きさの球で描く */
  bodies?: readonly NamedPoint[];
  /** 場面の大きさに入れない天体（回転座標系の月。軌道の広がりよりずっと遠いことがある）。`bodies` と同じに描く */
  farBodies?: readonly NamedPoint[];
  /** 宇宙機から地球への見通しの線（太陽に隠れていれば破線） */
  sight?: { from: Vec3; to: Vec3; blocked: boolean } | null;
  /** 球面の格子線を描くか（既定は描く。回転座標系では軸が天体の自転軸でないので描かない） */
  graticule?: boolean;
  surface?: SurfaceOverlay;
  /** 地球の海岸線（半径 1 の球面の上の線分の並び。球と一緒に回る） */
  coastline?: readonly Vec3[];
  /** 図の座標系の軸の名前（右下の軸に出す） */
  axes: AxisEnds;
  home: number;
  zoom: ZoomRequest | null;
  roll: RollRequest | null;
}

/** 場面の外側（軌道の広がりに対する、太陽の矢印の長さと赤道面の円盤の半径の比） */
const SUN_ARROW_RATIO = 1.3;
const PLANE_RATIO = 1.1;
/** 記号の画面の上の半径 [px]（平面の図の記号とそろえる） */
const SATELLITE_PX = 5;
const MARK_PX = 6;
const BODY_PX = 4;
const ORIGIN = new Float32Array(3);

/**
 * 軌道の 3D 図: 中心天体（球と格子線）・赤道面・描く区間の軌道（蝕の区間は軌道の上に太い帯）・太陽の向き・衛星。
 * 枠（Canvas・照明・視点の操作）は `kit/scene3d/SceneShell`（配置のページと同じ）で、右下にはその座標系の軸を出す。座標は API のサンプルを
 * 中心天体の半径で割り、地球の球面には API の自転角を適用する。
 */
export function ViewerScene({
  layers,
  extent,
  sun,
  satellite,
  rings = [],
  fitRings = false,
  fit = "all",
  marks = [],
  graticule = true,
  central = { radius: 1 },
  bodies = [],
  farBodies = [],
  sight = null,
  surface,
  coastline = [],
  axes,
  home,
  zoom,
  roll,
}: ViewerSceneProps) {
  const { scheme, tone, ui } = useHex();
  const { lookFrom } = useT().conditions.viewer.axes;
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
  const fitted = fittedLayers(layers, fit);
  const pathLines = (l: PathLayer) => (
    <PathLines
      key={layerKey(l)}
      layer={l}
      ink={ui.ink}
      ink3={ui.ink3}
      other={tone[OTHER_SHADOW_TONE]}
      color={tone[l.tone]}
    />
  );
  const ringLines = rings.map((points, i) => (
    // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
    <Line key={i} points={points as Vec3[]} color={ui.ink4} lineWidth={1} dashed />
  ));
  return (
    <SceneShell
      camera={camera}
      home={home}
      zoom={zoom}
      roll={roll}
      axes={{ ends: axes, label: lookFrom }}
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
          {!fitRings && ringLines}
          {layers.filter((l) => !fitted.includes(l)).map(pathLines)}
          <Bodies bodies={farBodies} />
          <Bodies bodies={bodies} />
          {marks.map(({ name, position }, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
            <group key={i}>
              <Glyph position={position} color={ui.ink} px={MARK_PX}>
                <octahedronGeometry args={[1]} />
              </Glyph>
              <Name text={name} position={position} />
            </group>
          ))}
          {satellite && (
            <Glyph position={satellite.position} color={tone[satellite.tone]} px={SATELLITE_PX}>
              <sphereGeometry args={[1, 16, 12]} />
            </Glyph>
          )}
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
          graticuleLines(central.radius).map((points, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: 固定の格子線
            <Line key={i} points={points} color={ui.ink4} lineWidth={1} />
          ))}
        {coastline.length > 0 && (
          <Line segments points={coastline as Vec3[]} color={ui.ink3} lineWidth={1.25} />
        )}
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
      {central.name && <Name text={central.name} position={[0, 0, central.radius]} />}
      <Anchors points={[...bodies, ...marks.filter((mk) => fit === "all" || !mk.muted)]} />
      {sight && (
        <Line
          // 実線と破線は材質が違うので、切り替わるときに作り直す
          key={sight.blocked ? "blocked" : "clear"}
          points={[sight.from, sight.to]}
          color={sight.blocked ? tone.red : ui.ink3}
          lineWidth={1}
          dashed={sight.blocked}
          dashSize={size * 0.03}
          gapSize={size * 0.03}
        />
      )}
      {fitRings && ringLines}
      {fitted.map(pathLines)}
    </SceneShell>
  );
}

/** 画面の上で一定の大きさの記号（`children` は半径 1 の形）。大きさは描く直前に決まる */
function Glyph({
  position,
  color,
  px,
  children,
}: {
  position: Vec3;
  color: string;
  /** 画面の上の半径 [px] */
  px: number;
  children: ReactNode;
}) {
  const onBeforeRender = useMemo(() => screenRadius(px), [px]);
  return (
    <mesh position={position} frustumCulled={false} onBeforeRender={onBeforeRender}>
      {children}
      <meshBasicMaterial color={color} />
    </mesh>
  );
}

/** 天体の小さな球と名前 */
function Bodies({ bodies }: { bodies: readonly NamedPoint[] }) {
  const { ui } = useHex();
  return bodies.map(({ name, position }) => (
    <group key={name}>
      <Glyph position={position} color={ui.ink3} px={BODY_PX}>
        <sphereGeometry args={[1, 16, 12]} />
      </Glyph>
      <Name text={name} position={position} />
    </group>
  ));
}

/** 全体を収める範囲に位置だけを入れる、見えない点（記号は大きさが視点で変わるので、範囲に入れない） */
function Anchors({ points }: { points: readonly NamedPoint[] }) {
  return points.map(({ position }, i) => (
    // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
    <points key={i} position={position} visible={false}>
      <bufferGeometry>
        <bufferAttribute attach="attributes-position" args={[ORIGIN, 3]} />
      </bufferGeometry>
    </points>
  ));
}

/**
 * 場面の点の右上に添える名前。DOM の文字（画面で同じ大きさ、本文と同じ字体）で、視点の操作はそのまま下の図へ通す。
 * 重なりの順は 0 に固定する（既定は大きな z-index で、図の右上の操作の帯を覆う）。置き場所は図の親の要素に決めて渡す
 * （省くと、描き始めた後に drei が置き場所を替えて React の根を作り直し、その後に描き直されない名前が空のまま残る）。
 */
function Name({ text, position }: { text: string; position: Vec3 }) {
  const host = useThree((s) => s.gl.domElement.parentElement);
  const portal = useMemo(() => (host ? { current: host } : undefined), [host]);
  return (
    <Html
      portal={portal}
      position={position}
      zIndexRange={[0, 0]}
      style={{ pointerEvents: "none" }}
    >
      <span
        data-testid="scene-name"
        className="absolute bottom-1 left-2 select-none whitespace-nowrap text-[11px] text-ink"
      >
        {text}
      </span>
    </Html>
  );
}

/** 区間の軌道の線と、蝕の区間の帯（本影は濃く、半影は淡く）。時刻が進んでも作り直さないよう memo にする */
const PathLines = memo(function PathLines({
  layer,
  color,
  ink,
  ink3,
  other,
}: {
  layer: PathLayer;
  color: string;
  ink: string;
  ink3: string;
  /** 中心天体でない天体の影の色 */
  other: string;
}) {
  const opacity = layerOpacity(layer) ?? 1;
  const pale = opacity < 1;
  return (
    <>
      {layer.eclipses.map((e, i) => (
        <Line
          // biome-ignore lint/suspicious/noArrayIndexKey: 並べ替えない固定の並び
          key={i}
          points={e.points}
          color={e.other ? other : e.kind === "umbra" ? ink : ink3}
          lineWidth={e.kind === "umbra" ? 7 : 6}
          transparent
          opacity={(e.kind === "umbra" ? 0.55 : 0.3) * opacity}
          depthWrite={false}
        />
      ))}
      <Line
        // 透明の有無は材質を作るときに決まるので、切り替わるときに作り直す
        key={pale ? "pale" : "chosen"}
        points={layer.points}
        color={color}
        lineWidth={pale ? 1 : 2}
        transparent={pale}
        opacity={opacity}
      />
    </>
  );
});

/** 太陽の向き: 原点から太陽の向きへ線と矢じり。蝕の間は薄い灰色にする */
function SunArrow({
  dir,
  inEclipse,
  length,
  name,
}: {
  dir: Vec3;
  inEclipse: boolean;
  length: number;
  name?: string;
}) {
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
      {name && <Name text={name} position={tip} />}
    </group>
  );
}
