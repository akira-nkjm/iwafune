import type { OrbitViewRotatingFrame } from "@/api/types";
import { type Dict, localized } from "@/i18n";
import type { AxisEnds } from "@/kit/scene3d/AxisGizmo";
import { originOf, partnerOf, xPointsAway } from "./rotating-model";

type ViewerTexts = Pick<Dict["conditions"]["viewer"], "axes">;

/** 名前のない向き */
const PLAIN = { mx: { note: "−x" }, my: { note: "−y" }, mz: { note: "−z" } } as const;

/** 慣性系の軸（J2000 平均赤道。中心天体が月や惑星でも同じ向き） */
export function inertialAxes(m: ViewerTexts): AxisEnds {
  return {
    ...PLAIN,
    px: { name: m.axes.equinox, note: m.axes.equinoxNote },
    py: { name: "y", note: "+y" },
    pz: { name: m.axes.north, note: m.axes.earthNorthNote },
  };
}

/** 日心の図の軸（J2000 平均黄道） */
export function heliocentricAxes(m: ViewerTexts): AxisEnds {
  return { ...inertialAxes(m), pz: { name: m.axes.eclipticNorth, note: m.axes.eclipticNorthNote } };
}

/** 回転座標系の軸。原点が組の副天体なら主天体が −x、原点が主天体なら副天体が +x */
export function rotatingAxes(rf: OrbitViewRotatingFrame, m: ViewerTexts): AxisEnds {
  const nameOf = (body: ReturnType<typeof partnerOf>) =>
    body ? localized(body.name.label, body.name.label_en) : "";
  const partner = nameOf(partnerOf(rf));
  const away = xPointsAway(rf);
  // 公転するのは副天体（主天体から見た動き）
  const secondary = away ? nameOf(originOf(rf)) : partner;
  const toward = { name: partner, note: m.axes.towardNote(partner) };
  return {
    ...PLAIN,
    px: away ? { name: m.axes.anti(partner), note: m.axes.awayNote(partner) } : toward,
    ...(away && { mx: toward }),
    py: { name: m.axes.motion, note: m.axes.motionNote(secondary) },
    pz: { name: m.axes.north, note: m.axes.orbitNorthNote(secondary) },
  };
}
