import { useMemo, useState } from "react";
import type { OrbitView, OrbitViewRotatingFrame } from "@/api/types";
import { localized, useT } from "@/i18n";
import { Segmented } from "@/kit/selection/Segmented";
import { EquiPlane } from "./EquiPlane";
import { LazySpaceView } from "./LazySpaceView";
import {
  companionsNow,
  companionsOf,
  originOf,
  type PlaneDim,
  partnerAtPhase,
  partnerOf,
  planeBounds,
  rotatingPath,
  toPlane,
} from "./rotating-model";
import { eclipseAt, orbitLayers, phaseTone, scale3, type Vec3, vecAt } from "./view-model";

/** 窓の決め方: 描く軌跡に合わせる、または原点のまわりを回る天体の輪も収める */
type Fit = "paths" | "all";

/**
 * 回転座標系の描画（x–y 平面か 3D）。座標・蝕・印・天体は API の値で、ここは描画に渡す形への並べ替えだけ。
 * 平面の初めの窓は軌跡に合わせ（軸は同じ縮尺）、輪（原点のまわりを回る天体）も収める切り替えを持つ。
 */
export function RotatingDrawing({
  view,
  frame,
  enabled,
  current,
  t,
  dim,
}: {
  view: OrbitView;
  frame: OrbitViewRotatingFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
  dim: PlaneDim;
}) {
  const msg = useT().conditions.viewer;
  // 描く区間のどれもこの座標系に軌道が無いときは、空の図でなく理由を出す（時刻の操作だけが残らないように）
  if (shownPaths(view, frame, enabled).length === 0)
    return <p className="text-ink-3 text-xs">{msg.rotating.noPaths}</p>;
  return dim === "plane" ? (
    <Plane view={view} frame={frame} enabled={enabled} current={current} t={t} />
  ) : (
    <Space view={view} frame={frame} enabled={enabled} current={current} t={t} />
  );
}

/** 描く区間の回転座標系の軌道（描く区間のうち、この座標系にあるもの） */
function shownPaths(view: OrbitView, frame: OrbitViewRotatingFrame, enabled: readonly number[]) {
  return enabled.flatMap((index) => {
    const path = rotatingPath(view, frame, index);
    return path ? [{ index, path }] : [];
  });
}

function Plane({
  view,
  frame,
  enabled,
  current,
  t,
}: {
  view: OrbitView;
  frame: OrbitViewRotatingFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
}) {
  const m = useT().conditions.viewer;
  const [fit, setFit] = useState<Fit>("paths");
  const origin = originOf(frame);
  const partner = partnerOf(frame);
  const rings = useMemo(
    () => companionsOf(frame).map((b) => toPlane(b.path?.position_m ?? [])),
    [frame],
  );
  const layers = useMemo(
    () => orbitLayers(shownPaths(view, frame, enabled), view.eclipses, toPlane),
    [view, frame, enabled],
  );
  const bounds = useMemo(
    () =>
      planeBounds(
        [...layers.flatMap((l) => l.points), ...(fit === "all" ? rings.flat() : [])],
        origin?.radius.si ?? 0,
      ),
    [layers, rings, fit, origin],
  );
  const marks = useMemo(
    () =>
      frame.marks.flatMap((mk) => {
        const e = view.events[mk.event];
        return e?.phase != null && enabled.includes(e.phase)
          ? [
              {
                key: `${mk.event}`,
                name: e.name,
                point: [mk.position_m[0], mk.position_m[1]] as [number, number],
              },
            ]
          : [];
      }),
    [view, frame, enabled],
  );
  const path = current === null ? null : rotatingPath(view, frame, current);
  const at = path ? vecAt(path.t_s, path.position_m, t) : null;
  const where = current === null ? null : partnerAtPhase(view, frame, current, t);
  const companions = current === null ? [] : companionsNow(frame, current, t);
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2">
      {rings.length > 0 && (
        <Segmented
          size="sm"
          className="self-start"
          label={m.rotating.fit}
          value={fit}
          options={[
            { value: "paths", label: m.rotating.fitPaths },
            { value: "all", label: m.rotating.fitRings },
          ]}
          onChange={setFit}
        />
      )}
      <div className="min-h-0 flex-1 overflow-hidden rounded-control border border-line">
        <EquiPlane
          testPrefix="rotating"
          label={m.rotating.plane}
          axes={{ x: m.rotating.axisX, y: m.rotating.axisY }}
          layers={layers}
          rings={rings}
          marks={marks}
          origin={{
            name: origin ? localized(origin.name.label, origin.name.label_en) : "",
            radius: origin?.radius.si ?? 0,
          }}
          partner={
            partner
              ? {
                  name: localized(partner.name.label, partner.name.label_en),
                  point: where ? [where[0], where[1]] : null,
                }
              : null
          }
          bodies={companions.map(({ body, at: p }) => ({
            key: body.body,
            name: localized(body.name.label, body.name.label_en),
            point: [p[0], p[1]],
          }))}
          satellite={
            at && current !== null ? { point: [at[0], at[1]], tone: phaseTone(current) } : null
          }
          bounds={bounds}
        />
      </div>
    </div>
  );
}

function Space({
  view,
  frame,
  enabled,
  current,
  t,
}: {
  view: OrbitView;
  frame: OrbitViewRotatingFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
}) {
  const m = useT().conditions.viewer;
  const origin = originOf(frame);
  const radius = origin?.radius.si ?? 0;
  const k = radius > 0 ? 1 / radius : 1;
  const paths = useMemo(() => shownPaths(view, frame, enabled), [view, frame, enabled]);
  const layers = useMemo(
    () => orbitLayers(paths, view.eclipses, (points) => scale3(points, k)),
    [paths, view.eclipses, k],
  );
  const extent = useMemo(() => {
    let max = radius;
    for (const { path } of paths) {
      for (const p of path.position_m) max = Math.max(max, Math.hypot(p[0], p[1], p[2]));
    }
    return radius > 0 ? max / radius : 1;
  }, [paths, radius]);
  const rings = useMemo(
    () => companionsOf(frame).map((b) => scale3((b.path?.position_m ?? []) as Vec3[], k)),
    [frame, k],
  );
  const one = (p: Vec3) => scale3([p], k)[0] ?? p;
  const marks = frame.marks.flatMap((mk) => {
    const e = view.events[mk.event];
    return e?.phase != null && enabled.includes(e.phase)
      ? [{ name: e.name, position: one(mk.position_m) }]
      : [];
  });
  const companions = current === null ? [] : companionsNow(frame, current, t);
  const path = current === null ? null : rotatingPath(view, frame, current);
  const at = path ? vecAt(path.t_s, path.position_m, t) : null;
  const partner = current === null ? null : partnerAtPhase(view, frame, current, t);
  const other = partnerOf(frame);
  const sunLike = other?.body === "sun";
  return (
    <section
      aria-label={m.rotating.space}
      data-testid="orbit-3d"
      className="relative min-h-0 flex-1 overflow-hidden rounded-control border border-line"
    >
      <LazySpaceView
        layers={layers}
        extent={extent}
        graticule={false}
        rings={rings}
        marks={marks}
        central={{
          radius: 1,
          name: origin ? localized(origin.name.label, origin.name.label_en) : undefined,
        }}
        farBodies={companions.map(({ body, at: p }) => ({
          name: localized(body.name.label, body.name.label_en),
          position: one(p),
        }))}
        sun={
          partner
            ? {
                name: other ? localized(other.name.label, other.name.label_en) : undefined,
                dir: partner,
                inEclipse:
                  sunLike && current !== null && eclipseAt(view.eclipses, current, t) === "umbra",
              }
            : null
        }
        satellite={at && current !== null ? { position: one(at), tone: phaseTone(current) } : null}
      />
    </section>
  );
}

/** 座標系の説明（名前・原点・+x の向き）と、1 周だけ取った周期的な軌道の注記 */
export function RotatingNotes({
  frame,
  enabled,
  phaseName,
}: {
  frame: OrbitViewRotatingFrame;
  enabled: readonly number[];
  phaseName: (index: number) => string;
}) {
  const m = useT().conditions.viewer.rotating;
  const origin = originOf(frame);
  const partner = partnerOf(frame);
  const originName = origin ? localized(origin.name.label, origin.name.label_en) : "";
  const partnerName = partner ? localized(partner.name.label, partner.name.label_en) : "";
  const frameName = localized(frame.name.label, frame.name.label_en);
  const away = frame.origin === frame.secondary;
  const oneRevolution = frame.phases
    .filter((p) => p.one_period_only && enabled.includes(p.phase))
    .map((p) => phaseName(p.phase));
  return (
    <>
      <p className="text-ink-3 text-xs" data-testid="rotating-caption">
        {away
          ? m.captionAway(frameName, originName, partnerName)
          : m.captionToward(frameName, originName, partnerName)}
      </p>
      {oneRevolution.length > 0 && (
        <p className="text-ink-3 text-xs" data-testid="rotating-one-period">
          {m.onePeriod(oneRevolution.join(", "))}
        </p>
      )}
    </>
  );
}
