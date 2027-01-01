import { Edges, Grid, Line, TransformControls } from "@react-three/drei";
import { invalidate, useThree } from "@react-three/fiber";
import { useEffect, useMemo, useRef, useState } from "react";
import type { BufferGeometry, Material, Mesh } from "three";
import { ArrowHelper, Color, DoubleSide, Quaternion, Vector3 } from "three";
import type { RollRequest } from "@/kit/scene3d/CameraMover";
import { SceneShell } from "@/kit/scene3d/SceneShell";
import type { ZoomRequest } from "@/kit/scene3d/ViewInput3D";
import { useHex } from "@/lib/theme";
import { paletteFor, type Scheme, toneHexFor, uiHexFor } from "@/lib/tone";
import { PoseEpochs, restoreIfCurrent, restoreIfUnmoved } from "./placement-revert";
import {
  type Axis3D,
  axisColor,
  type Box3D,
  bodyGeometry,
  boxMaterial,
  CONE_OPACITY,
  type Cone3D,
  ellipsoidRings,
  pickBox,
  type Q4,
  type SunArrow,
  type sceneDimensions,
  type V3,
} from "./scene";
import { boundsKey } from "./shape-file";
import { DEFAULT_SCENE_HELPERS, type FocusRequest, type SceneHelpers } from "./visibility";

/** 押してから離すまでにこれより動いたらドラッグ（視点の操作）とみなし、クリックにしない [px] */
const CLICK_SLOP_PX = 4;

const NO_SHAPES: ReadonlyMap<string, BufferGeometry> = new Map();

/** 縁の線を引く形状の三角形の数の上限（縁の検出は三角形の数に比例して画面を止めるので、細かい形状は面だけ描く） */
const EDGE_TRIANGLES = 100_000;

export type TransformMode = "translate" | "rotate";

/** 箱を動かす編集（構造の配置）。操作の種類・並進のスナップと、離したときに 1 回呼ぶ `onPlace` */
export interface SceneEdit {
  mode: TransformMode;
  /** 並進のスナップ [m] */
  snap: number;
  /** 編集の対象の形態（無ければ空）。替わったら、前の形態で出した保存の失敗では箱を戻さない */
  scope: string;
  /** 動かし終えた箱の機体座標の位置 [m] と姿勢 [w, x, y, z] */
  onPlace: (
    id: string,
    position: V3,
    orientation: Q4,
    onFailed: () => void,
    /** 保存と、そのあとの設計の読み直しが終わったとき */
    onSaved: () => void,
  ) => void;
}

/**
 * 機体座標系（+Z を上）で部品の箱を描く。`edit` があれば、選んだ箱に TransformControls を付け、離したときに
 * `edit.onPlace` を 1 回呼ぶ（無ければ選ぶだけ）。
 */
export function Scene3D({
  boxes,
  dimensions,
  selected,
  onSelect,
  com,
  axes,
  edit,
  structureOpacity,
  helpers = DEFAULT_SCENE_HELPERS,
  focus = null,
  home = 0,
  zoom = null,
  roll = null,
  cones = [],
  sun = null,
  shapes = NO_SHAPES,
}: {
  boxes: Box3D[];
  dimensions: ReturnType<typeof sceneDimensions>;
  selected: string | null;
  onSelect: (id: string | null) => void;
  /** 重心（機体座標、m） */
  com?: V3 | null;
  /** 方向ベクトルの矢印（null なら描かない） */
  axes?: Axis3D[] | null;
  /** 箱を動かせるとき（無ければ表示だけ） */
  edit?: SceneEdit;
  /** 構造の不透明度。省略すると従来の熱の表示を保つ。 */
  structureOpacity?: number;
  /** 座標の表示（原点の軸・地面の格子・画面隅の軸）。省略するとすべて出す */
  helpers?: SceneHelpers;
  /** 視点を寄せる部品（ツリーで押したとき。描いていない部品なら何もしない） */
  focus?: FocusRequest | null;
  /** 視野と噴流の円錐（`helpers.fov`・`helpers.plume` のときだけ描く） */
  cones?: Cone3D[];
  /** 太陽の矢印（機体座標系の方向で、原点から描く。無ければ描かない。出し入れは呼び出し側が `helpers.sun` で決める） */
  sun?: SunArrow | null;
  /** 形状ファイルで描く部品（部品座標。`helpers.shapes` のときだけ、箱の代わりに描く） */
  shapes?: ReadonlyMap<string, BufferGeometry>;
  /** ホームポジションに戻す依頼（押した回数。0 は依頼なし）。増えるたびに初めの向きへ戻し、全体が収まるまで引く */
  home?: number;
  /** ボタンからの拡大・縮小の依頼（`ViewInput3D`）。無ければ依頼なし */
  zoom?: ZoomRequest | null;
  /** ボタンからの、視線まわりに画面を回す依頼。無ければ依頼なし */
  roll?: RollRequest | null;
}) {
  const { scheme, tone, ui } = useHex();
  const [target, setTarget] = useState<Mesh | null>(null);
  // 押したときの画面の位置（離したときに動いていればドラッグ）と、つまみ（TransformControls）を押したか
  const pressed = useRef<{ x: number; y: number; handle: boolean } | null>(null);
  // つまみの `onMouseDown` は、同じ押下の `onPointerDown` より先に呼ばれる。そこで立て、`onPointerDown` が読んで下ろす
  const handlePressed = useRef(false);
  // 選択を変えない押下: つまみを押したとき（奥の部品にも当たるため）と、ドラッグしたとき
  const keepsSelection = (e: MouseEvent) =>
    pressed.current !== null &&
    (pressed.current.handle ||
      Math.hypot(e.clientX - pressed.current.x, e.clientY - pressed.current.y) > CLICK_SLOP_PX);
  // TransformControls を掴んだときの位置・姿勢（離したときに動いたかを比べる）
  const grabbed = useRef<{ p: Vector3; q: Quaternion } | null>(null);
  // 失敗の復元の世代: 形態を替えたとき（全部品）・その部品の保存済みの姿勢が更新されたとき（その部品）に進める。
  // 選択が替わっただけでは進めない（保存中に別の部品を選んでも、前の部品の失敗は戻す）
  const epochs = useRef(new PoseEpochs());
  const scope = edit?.scope ?? "";
  const savedPoses = JSON.stringify(boxes.map((b) => [b.id, b.position, b.orientation]));
  // biome-ignore lint/correctness/useExhaustiveDependencies: `savedPoses` は箱の姿勢の文字列で、替わったときだけ世代を見直す
  useEffect(() => {
    epochs.current.observe(
      scope,
      new Map(boxes.map((b) => [b.id, JSON.stringify([b.position, b.orientation])])),
    );
  }, [scope, savedPoses]);
  // 保存済みの姿勢の今の値（ドラッグの保存が終わったときに、あとから読む）
  const latest = useRef(boxes);
  useEffect(() => {
    latest.current = boxes;
  }, [boxes]);
  const ids = new Set(boxes.map((b) => b.id));
  // 選んだ部品があれば、ほかの部品を淡く描く
  const shapeOf = (b: Box3D) => (helpers.shapes ? shapes.get(b.id) : undefined);
  const dimmed = (id: string) => selected !== null && ids.has(selected) && id !== selected;
  return (
    // 枠（Canvas・照明・視点の操作・ビューキューブ）は `kit/scene3d/SceneShell`。ここは箱と、箱に付くものを渡す
    <SceneShell
      camera={{
        position: [dimensions.cameraX, dimensions.cameraY, dimensions.cameraZ],
        near: dimensions.near,
        far: dimensions.far,
      }}
      home={home}
      zoom={zoom}
      roll={roll}
      focus={focus}
      content={helpers.shapes ? boundsKey(shapes) : ""}
      gizmo={helpers.gizmo}
      onPointerDown={(e) => {
        pressed.current = { x: e.clientX, y: e.clientY, handle: handlePressed.current };
        handlePressed.current = false;
      }}
      onPointerMissed={(e) => {
        if (!keepsSelection(e)) onSelect(null);
      }}
      behind={
        <>
          {helpers.grid && (
            <Grid
              rotation={[Math.PI / 2, 0, 0]}
              args={[dimensions.grid, dimensions.grid]}
              cellSize={dimensions.gridCell}
              sectionSize={dimensions.gridSection}
              cellColor={ui.tick}
              sectionColor={tone.gray}
              fadeDistance={dimensions.gridFade}
              infiniteGrid
            />
          )}
          {helpers.origin && <axesHelper args={[dimensions.axes]} />}
        </>
      }
      outside={
        <>
          {/* 円錐は全体を収める範囲（Bounds）に入れない（広い円錐で機体が小さく映らないように）。部品の位置・姿勢に置く */}
          {cones
            .filter((c) => helpers[c.helper])
            .map((c) => {
              const b = boxes.find((x) => x.id === c.part);
              return b ? (
                <group
                  key={c.id}
                  position={b.position}
                  quaternion={[
                    b.orientation[1],
                    b.orientation[2],
                    b.orientation[3],
                    b.orientation[0],
                  ]}
                >
                  <ConeMark
                    cone={c}
                    length={dimensions.coneLength}
                    color={c.helper === "plume" ? tone.orange : b.color}
                  />
                </group>
              ) : null;
            })}
          {sun && <SunArrowMark sun={sun} dimensions={dimensions} scheme={scheme} />}
          {com && <CenterOfMass position={com} radius={dimensions.comRadius} scheme={scheme} />}
          {edit && target && selected && (
            <TransformControls
              object={target}
              mode={edit.mode}
              translationSnap={edit.snap}
              rotationSnap={Math.PI / 12}
              size={0.7}
              onMouseDown={() => {
                handlePressed.current = true;
                grabbed.current = { p: target.position.clone(), q: target.quaternion.clone() };
              }}
              onMouseUp={() => {
                const p = target.position;
                const q = target.quaternion;
                const from = grabbed.current;
                grabbed.current = null;
                // 掴んで離しただけ（動いていない）なら書かない。押すだけで配置の変更が保存されないように
                if (from?.p.equals(p) && from.q.equals(q)) return;
                // 弾かれたら（検証エラーなど）mesh を掴む前へ戻す。props の再適用では戻らない
                const placed = { p: p.clone(), q: q.clone() };
                const id = selected;
                const requested = epochs.current.of(id);
                const restore = () =>
                  from &&
                  restoreIfCurrent(() => epochs.current.of(id), requested, target, placed, from);
                // 読み直しが届く前に元に戻すと、保存済みの姿勢は前に描いたときと同じになり、props は当て直されない。
                // 保存が終わったら、動かした先に残った mesh を保存済みの姿勢へ合わせる（読み直しの描画が済むよう 1 コマ待つ）
                const sync = () =>
                  requestAnimationFrame(() => {
                    const saved = latest.current.find((b) => b.id === id);
                    if (!saved) return;
                    restoreIfUnmoved(target, placed, {
                      p: new Vector3(...saved.position),
                      q: new Quaternion(...xyzw(saved.orientation)),
                    });
                    invalidate();
                  });
                edit.onPlace(id, [p.x, p.y, p.z], [q.w, q.x, q.y, q.z], restore, sync);
              }}
            />
          )}
        </>
      }
    >
      {boxes.map((b) => (
        <mesh
          key={b.id}
          name={b.id}
          ref={b.id === selected ? setTarget : undefined}
          position={b.position}
          quaternion={xyzw(b.orientation)}
          onClick={(e) => {
            e.stopPropagation();
            // つまみの押下と、視点を回す・動かすドラッグの終わりはクリックとして扱わない（選択が奥へ移ったり外れたりしないように）
            if (keepsSelection(e.nativeEvent)) return;
            // 光線上の当たり（近い順）のうち、箱の面（name = 部品の ID の mesh）に当たったものだけを数える。
            // 縁の線・軸の矢印の線は three の既定では 1 m 以内を通れば当たりになり、離れた部品を拾うため
            const hits = e.intersections
              .map((hit) => hit.object.name)
              .filter((name) => ids.has(name));
            // 箱の面に当たらなければ（縁の線などに当たっただけなら）、何も無い所を押したのと同じく選択を外す
            onSelect(pickBox(hits, selected));
          }}
        >
          <PartGeometry box={b} shape={shapeOf(b)} />
          <meshStandardMaterial
            {...boxMaterial(
              b,
              b.id === selected,
              structureOpacity,
              dimmed(b.id),
              helpers.wireframe,
            )}
          />
          {triangles(shapeOf(b)) > EDGE_TRIANGLES ? null : !shapeOf(b) &&
            b.sized &&
            b.shape === "sphere" ? (
            // 球面は辺の検出では線が出ないので、断面の輪で輪郭を描く
            ellipsoidRings(b.size).map((points) => (
              <Line
                key={points[1]?.join(",")}
                points={points}
                color={b.id === selected ? ui.ink : dimmed(b.id) ? ui.tick : ui.ink3}
                lineWidth={b.id === selected ? 2 : 1}
                raycast={() => null}
              />
            ))
          ) : (
            // 円柱は側面の継ぎ目に線を引かず、上下の縁だけを描く（箱の辺は 90° なので閾値の影響を受けない）
            <Edges
              threshold={30}
              color={b.id === selected ? ui.ink : dimmed(b.id) ? ui.tick : ui.ink3}
              lineWidth={b.id === selected ? 2 : 1}
            />
          )}
          {axes
            ?.filter((a) => a.part === b.id)
            .map((a) => (
              <primitive
                key={a.id}
                object={
                  new ArrowHelper(
                    new Vector3(...a.dir),
                    new Vector3(),
                    dimensions.arrow,
                    new Color(axisColor(scheme, a.order)),
                    dimensions.arrowHead,
                    dimensions.arrowWidth,
                  )
                }
              />
            ))}
        </mesh>
      ))}
    </SceneShell>
  );
}

/** 姿勢 [w, x, y, z] を three の並び [x, y, z, w] にする */
const xyzw = ([w, x, y, z]: Q4): Q4 => [x, y, z, w];

const triangles = (g: BufferGeometry | undefined) => (g?.getAttribute("position").count ?? 0) / 3;

/** 日陰のときの太陽の矢印の不透明度（消さずに薄く描き、向きは読めるようにする） */
const SUN_ECLIPSE_OPACITY = 0.25;

/**
 * 太陽の矢印: 機体の原点から太陽の向きへ。機体座標系の向きをそのまま three.js に渡す（箱・方向の属性の矢印と同じ座標。
 * 場面は機体座標系なので変換は要らない）。ArrowHelper は 1 つ作って、時刻が進むたびに向きと色だけ更新する（再生中に作り直さない）。
 * 全体を収める範囲（Bounds）には入れない。クリックの当たりには数えない。
 */
/** 部品のジオメトリ: 形状ファイルがあればその形、大きさがあれば箱・円柱・球、無ければ取付点の印（ひし形） */
function PartGeometry({ box, shape }: { box: Box3D; shape: BufferGeometry | undefined }) {
  // 形状は `useShapeFiles` が持ち、そこで捨てる（ここで外れても捨てない）
  if (shape) return <primitive object={shape} attach="geometry" dispose={null} />;
  if (!box.sized) return <octahedronGeometry args={[box.size[0] / 2]} />;
  return <EnvelopeGeometry box={box} />;
}

/** 外接する箱の中の形（箱・円柱・球）のジオメトリ。寸法が替わったときだけ作り直し、古いものは捨てる */
function EnvelopeGeometry({ box }: { box: Box3D }) {
  const [x, y, z] = box.size;
  const geometry = useMemo(
    () => bodyGeometry(box.shape, box.axis, [x, y, z]),
    [box.shape, box.axis, x, y, z],
  );
  useEffect(() => () => geometry.dispose(), [geometry]);
  return <primitive object={geometry} attach="geometry" />;
}

function SunArrowMark({
  sun,
  dimensions,
  scheme,
}: {
  sun: SunArrow;
  dimensions: ReturnType<typeof sceneDimensions>;
  scheme: Scheme;
}) {
  const tone = toneHexFor(scheme);
  const invalidate = useThree((state) => state.invalidate);
  const { sunArrow: length, arrowHead: head, arrowWidth: width } = dimensions;
  const arrow = useMemo(() => {
    const a = new ArrowHelper(new Vector3(0, 0, 1), new Vector3(), length, tone.gold, head, width);
    a.line.raycast = () => null;
    a.cone.raycast = () => null;
    return a;
  }, [length, head, width, tone.gold]);
  useEffect(() => () => arrow.dispose(), [arrow]);
  const [x, y, z] = sun.dir;
  const { eclipse } = sun;
  useEffect(() => {
    const dir = new Vector3(x, y, z);
    if (dir.lengthSq() === 0) return;
    arrow.setDirection(dir.normalize());
    arrow.setColor(eclipse ? tone.gray : tone.gold);
    for (const m of [arrow.line.material as Material, arrow.cone.material as Material]) {
      m.transparent = eclipse;
      m.opacity = eclipse ? SUN_ECLIPSE_OPACITY : 1;
    }
    // frameloop="demand" では、向きの更新を描き直しの依頼で反映する
    invalidate();
  }, [arrow, x, y, z, eclipse, tone.gray, tone.gold, invalidate]);
  return <primitive object={arrow} />;
}

/** 重心の記号の 8 分割（経度 4 × 緯度 2）。隣り合う区画が白と黒になるよう互い違いに塗る */
const COM_OCTANTS = [0, 1, 2, 3].flatMap((i) =>
  [0, 1].map((j) => ({ i, j, dark: (i + j) % 2 === 0 })),
);

/**
 * 重心の記号（CAD の重心マーク）: 球を 8 つに分けて白と黒を互い違いに塗る。部品に隠れても見えるよう奥行きの判定をしない。
 */
function CenterOfMass({
  position,
  radius,
  scheme,
}: {
  position: V3;
  radius: number;
  scheme: Scheme;
}) {
  const ui = uiHexFor(scheme);
  return (
    // 球の極（three の球は Y 軸）を機体の +Z に向け、白黒の境目の 1 本を水平にする
    <group position={position} rotation={[Math.PI / 2, 0, 0]}>
      {COM_OCTANTS.map(({ i, j, dark }) => (
        <mesh key={`${i}-${j}`} renderOrder={10}>
          <sphereGeometry
            args={[radius, 12, 8, (i * Math.PI) / 2, Math.PI / 2, (j * Math.PI) / 2, Math.PI / 2]}
          />
          <meshBasicMaterial color={dark ? ui.ink : paletteFor(scheme).inverse} depthTest={false} />
        </mesh>
      ))}
    </group>
  );
}

const UP = new Vector3(0, 1, 0);

/**
 * 視野・噴流の円錐（部品の位置・姿勢の group の子。部品座標。色は、視野は部品の箱と同じ、噴流はオレンジ）。頂点は API の値、底は開く向きに置く。
 * three の円錐は +Y が頂点なので、+Y を開く向きの逆に回し、中心を頂点から開く向きに高さの半分ずらす。クリックの当たりには数えない。
 */
function ConeMark({ cone, length, color }: { cone: Cone3D; length: number; color: string }) {
  const dir = new Vector3(...cone.dir);
  const center = new Vector3(...cone.apex).addScaledVector(dir, length / 2);
  const rotation = new Quaternion().setFromUnitVectors(UP, dir.clone().negate());
  return (
    <mesh position={center} quaternion={rotation} raycast={() => null}>
      <coneGeometry args={[length * Math.tan(cone.halfAngle), length, 32, 1, true]} />
      <meshBasicMaterial
        color={color}
        transparent
        opacity={CONE_OPACITY[cone.helper]}
        depthWrite={false}
        side={DoubleSide}
      />
    </mesh>
  );
}
