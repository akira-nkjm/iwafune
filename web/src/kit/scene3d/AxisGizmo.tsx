import { useThree } from "@react-three/fiber";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  type Camera,
  CanvasTexture,
  type Object3D,
  type Sprite,
  SRGBColorSpace,
  Vector3,
} from "three";
import { paletteFor, type Scheme } from "@/lib/tone";
import type { V3 } from "./types";
import { type CubeView, type FACE_LABELS, viewBySign } from "./view-cube";

/** 座標系の軸の向き（ビューキューブの面と同じ名前） */
export type AxisKey = keyof typeof FACE_LABELS;

/** 軸の先 1 つの説明。`name` は軸の先に書く短い名前（無ければ点だけ）、`note` は載せたときの説明 */
export interface AxisEnd {
  name?: string;
  note: string;
}

/** 座標系の 6 つの向きの説明 */
export type AxisEnds = Readonly<Record<AxisKey, AxisEnd>>;

const SIGNS = {
  px: [1, 0, 0],
  mx: [-1, 0, 0],
  py: [0, 1, 0],
  my: [0, -1, 0],
  pz: [0, 0, 1],
  mz: [0, 0, -1],
} satisfies Record<AxisKey, V3>;
const KEYS = Object.keys(SIGNS) as AxisKey[];

/** 中心から軸の先までの長さ・先の点の半径・押せる範囲の半径 [px]（GizmoHelper の画面の隅の座標系は 1 単位 = 1 px） */
const LENGTH = 36;
const DOT = 4;
const HIT = 10;
/** 名前の文字の大きさ・まわりの余白 [px] と、貼り絵の細かさ（1 px あたりの画素） */
const FONT_PX = 11;
const PAD_PX = 2;
const RESOLUTION = 3;

/** 軸がこれより視線に近い（画面の上で短い）と、名前がほかの軸に重なるので出さない */
const FACING = 0.3;

/** 名前の貼り絵（地は透明）と、画面の上の大きさ [px] */
function nameTexture(text: string, ink: string) {
  const canvas = document.createElement("canvas");
  const g = canvas.getContext("2d");
  const font = `600 ${FONT_PX * RESOLUTION}px ${getComputedStyle(document.body).fontFamily}`;
  if (g) g.font = font;
  const width = Math.ceil((g?.measureText(text).width ?? 0) / RESOLUTION) + 2 * PAD_PX;
  const height = FONT_PX + 2 * PAD_PX;
  canvas.width = width * RESOLUTION;
  canvas.height = height * RESOLUTION;
  if (g) {
    // 大きさを変えると描画の設定は初めに戻るので、字体をもう一度決める
    g.font = font;
    g.fillStyle = ink;
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.fillText(text, canvas.width / 2, canvas.height / 2);
  }
  const texture = new CanvasTexture(canvas);
  texture.colorSpace = SRGBColorSpace;
  return { texture, width, height };
}

/** 軸の先の名前。画面の上で軸が伸びる向きの外側に置き、どの視点でも線や点に重ならないようにする */
function AxisName({ text, ink, sign }: { text: string; ink: string; sign: V3 }) {
  const { texture, width, height } = useMemo(() => nameTexture(text, ink), [text, ink]);
  useEffect(() => () => texture.dispose(), [texture]);
  const place = useCallback(
    function (this: Object3D, _gl: unknown, _scene: unknown, camera: Camera) {
      const sprite = this as Sprite;
      const d = new Vector3(...sign)
        .transformDirection(sprite.matrixWorld)
        .transformDirection(camera.matrixWorldInverse);
      const { x, y } = nameOffset(d.x, d.y, width, height);
      sprite.center.set(0.5 - x / width, 0.5 - y / height);
      sprite.material.opacity = Math.hypot(d.x, d.y) < FACING ? 0 : 1;
    },
    [sign, width, height],
  );
  return (
    <sprite scale={[width, height, 1]} renderOrder={1} onBeforeRender={place}>
      <spriteMaterial map={texture} depthTest={false} toneMapped={false} />
    </sprite>
  );
}

/** 軸の先から名前の中心までのずれ [px]。軸の画面の上の向き `dx`・`dy` へ、点と名前が触れない所まで離す */
export function nameOffset(dx: number, dy: number, width: number, height: number) {
  const length = Math.hypot(dx, dy) || 1;
  return {
    x: (dx / length) * (width / 2 + DOT),
    y: (dy / length) * (height / 2 + DOT),
  };
}

/**
 * 座標系の軸（`GizmoHelper` の中に置く。カメラに合わせて回る）。原点から 6 つの向きへ線を引き、先の点を押すと、その側から見る
 * 向き（`view-cube.ts` の面の向き）を `onPick` に渡す。名前のある向きは濃く、名前のない向きは淡く小さく描く。
 */
export function AxisGizmo({
  scheme,
  axes,
  onPick,
  label,
}: {
  scheme: Scheme;
  axes: AxisEnds;
  onPick: (view: CubeView) => void;
  /** 載せたときの説明（ツールチップ）の文 */
  label: (note: string) => string;
}) {
  const gl = useThree((s) => s.gl);
  const p = paletteFor(scheme);
  const [hover, setHover] = useState<AxisKey | null>(null);
  const title = hover ? label(axes[hover].note) : "";
  useEffect(() => {
    const el = gl.domElement;
    el.style.cursor = title ? "pointer" : "";
    el.title = title;
    return () => {
      el.style.cursor = "";
      el.title = "";
    };
  }, [gl, title]);
  return KEYS.map((key) => {
    const sign = SIGNS[key];
    const { name } = axes[key];
    const color = hover === key ? p.accent : name ? p.ink : p["ink-4"];
    return (
      // biome-ignore lint/a11y/noStaticElementInteractions: three.js の group（DOM の要素ではない）
      <group
        key={key}
        onPointerOver={(e) => {
          e.stopPropagation();
          setHover(key);
        }}
        onPointerOut={(e) => {
          e.stopPropagation();
          setHover((h) => (h === key ? null : h));
        }}
        onClick={(e) => {
          e.stopPropagation();
          const view = viewBySign(sign);
          if (view) onPick(view);
        }}
      >
        <mesh
          position={[(sign[0] * LENGTH) / 2, (sign[1] * LENGTH) / 2, (sign[2] * LENGTH) / 2]}
          scale={[
            sign[0] === 0 ? 1.5 : LENGTH,
            sign[1] === 0 ? 1.5 : LENGTH,
            sign[2] === 0 ? 1.5 : LENGTH,
          ]}
        >
          <boxGeometry />
          <meshBasicMaterial color={color} toneMapped={false} />
        </mesh>
        <group position={[sign[0] * LENGTH, sign[1] * LENGTH, sign[2] * LENGTH]}>
          <mesh>
            <sphereGeometry args={[name ? DOT : DOT * 0.7, 16, 12]} />
            <meshBasicMaterial color={color} toneMapped={false} />
          </mesh>
          {/* 点が小さいので、押せる範囲だけを広げる */}
          <mesh visible={false}>
            <sphereGeometry args={[HIT, 12, 8]} />
          </mesh>
          {name && <AxisName text={name} ink={color} sign={sign} />}
        </group>
      </group>
    );
  });
}
