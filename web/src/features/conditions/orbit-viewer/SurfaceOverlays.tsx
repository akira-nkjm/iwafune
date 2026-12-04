// 球と一緒に回る局、可視の線、衛星方向を軸にした球面の小円。

import { Line } from "@react-three/drei";
import { useMemo } from "react";
import { Quaternion, Vector3 } from "three";
import { useHex } from "@/lib/theme";
import type { Tone } from "@/lib/tone";
import type { SurfaceOverlay } from "./overlay-model";
import { unit, type Vec3 } from "./view-model";

const SPIN_AXIS = new Vector3(0, 0, 1);
const CIRCLE_POINTS = 96;

/** API の自転角で局の記号を回し、可視の局から衛星への線を足す。 */
export function SurfaceStations({
  surface,
  satellite,
}: {
  surface: SurfaceOverlay;
  satellite: Vec3 | undefined;
}) {
  const { tone } = useHex();
  return surface.stations.map((s) => {
    const position = new Vector3(...s.fixed).applyAxisAngle(SPIN_AXIS, surface.rotation);
    return (
      <group key={s.id}>
        <mesh position={position}>
          <sphereGeometry args={[0.016, 16, 12]} />
          <meshBasicMaterial color={tone[s.tone]} />
        </mesh>
        {s.visible && satellite && (
          <Line points={[position, satellite]} color={tone[s.tone]} lineWidth={2} />
        )}
      </group>
    );
  });
}

/** API の角半径で描く小円。円の法線を中心から衛星へ向ける。 */
export function SurfaceFootprint({
  radius,
  satellite,
  color,
}: {
  radius: number;
  satellite: Vec3;
  color: Tone;
}) {
  const { tone } = useHex();
  const dir = unit(satellite);
  const points = useMemo(() => {
    const r = Math.sin(radius);
    const z = Math.cos(radius);
    return Array.from({ length: CIRCLE_POINTS + 1 }, (_, i): Vec3 => {
      const t = (i / CIRCLE_POINTS) * 2 * Math.PI;
      return [r * Math.cos(t), r * Math.sin(t), z];
    });
  }, [radius]);
  if (!dir) return null;
  const orientation = new Quaternion().setFromUnitVectors(SPIN_AXIS, new Vector3(...dir));
  return (
    <group quaternion={orientation}>
      <Line
        points={points}
        color={tone[color]}
        lineWidth={1.75}
        dashed
        dashSize={0.025}
        gapSize={0.012}
      />
    </group>
  );
}
