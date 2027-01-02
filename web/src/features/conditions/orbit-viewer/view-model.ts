/**
 * 軌道ビューアの描画用の変換（DOM・three.js を使わない純粋な関数）。API（`OrbitView`）の間引いたサンプルから、
 * 時刻の位置（サンプルの間は線形補間。描くためだけの補間で、伝播ではない）・蝕の区間の線・地上軌跡の上の直下点を作る。
 * 物理は計算しない: 位置・時刻・蝕の区間・太陽の向きはすべて API の値。ここは並べ替えと切り出しだけ。
 */
import type {
  CentralBody,
  OrbitView,
  OrbitViewBodies,
  OrbitViewEclipse,
  OrbitViewFrame,
  OrbitViewGroundTrack,
  OrbitViewKind,
  OrbitViewPath,
  OrbitViewPhase,
} from "@/api/types";
import type { Tone } from "@/lib/tone";

export type Vec3 = [number, number, number];
/** 地上軌跡の点（経度 [deg]、緯度 [deg]） */
export type LonLat = [number, number];

/**
 * 区間の色の順（フェーズの並びの順に割り当てる）。区間ごとの色はカテゴリ色（`lib/tone.ts`）から取る。灰色は塗り専用で
 * 蝕・地上局の記号に使うので外し、蝕の線は色相を持たない（ink）にして区間の色と混ざらないようにする。
 */
export const PHASE_TONES: readonly Tone[] = [
  "blue",
  "orange",
  "teal",
  "violet",
  "green",
  "magenta",
  "gold",
  "red",
  "navy",
  "rose",
];

/** 区間の色（区間の添字から。足りなければ繰り返す） */
export function phaseTone(index: number): Tone {
  return (
    PHASE_TONES[((index % PHASE_TONES.length) + PHASE_TONES.length) % PHASE_TONES.length] ?? "blue"
  );
}

/** 区間の見出し（名前 → 軌道の表示名 → ID の順。どれも無ければ `fallback`） */
export function phaseTitle(phase: OrbitViewPhase, fallback: string): string {
  return phase.name ?? phase.orbit_label ?? phase.id ?? fallback;
}

/** 描ける区間か（軌道が作れて、サンプルを取れた。不足入力が残っていても、取れたサンプルは描く） */
export function isViewable(phase: OrbitViewPhase): boolean {
  return phase.path !== null && phase.error === null;
}

/** 描けない区間の理由の種類（不足入力があるか、サンプルの失敗か） */
export function unviewableReason(phase: OrbitViewPhase): "missing" | "error" | null {
  if (isViewable(phase)) return null;
  if (phase.missing.length > 0) return "missing";
  return "error";
}

/** 見方（`frames[].views`）のうち 3D と 2D の地上軌跡だけ（日心の黄道面は `isHeliocentric` で別に扱う） */
export type EarthView = Extract<OrbitViewKind, "space" | "ground_track">;

export function earthViews(frame: OrbitViewFrame): EarthView[] {
  return frame.views.filter((v): v is EarthView => v === "space" || v === "ground_track");
}

/** 日心（見方に黄道面を持つ）フレームか。日心の見方（黄道面と 3D）で見る */
export function isHeliocentric(frame: OrbitViewFrame): boolean {
  return frame.views.includes("ecliptic");
}

/** ビューアで見られるフレーム（中心天体の見方か日心の見方を持つもの。名前では選ばず、API の見方で決める） */
export function viewerFrames(view: OrbitView): OrbitViewFrame[] {
  return view.frames.filter((f) => isHeliocentric(f) || earthViews(f).length > 0);
}

/** フレームの区間（`phases` の添字に対応する区間）のうち描けるものの添字 */
export function viewableIndices(view: OrbitView, frame: OrbitViewFrame): number[] {
  return frame.phases.filter((i) => {
    const p = view.phases[i];
    return p !== undefined && isViewable(p);
  });
}

/** フェーズの一覧の 1 まとまり: 中心天体が同じ区間。`frame` が無ければ、見られるフレームの無い区間（描けないもの） */
export interface PhaseGroup {
  frame: OrbitViewFrame | null;
  indices: number[];
}

/**
 * 一覧を中心天体ごとに分ける（フレームの並びの順）。サンプルを取れずどのフレームの `phases` にも入らない区間も、中心天体が同じ
 * フレームに入れる（不足入力と失敗の理由を見せるため）。合うフレームが無い区間は最後にまとめる。空のまとまりは出さない。
 */
export function phaseGroups(view: OrbitView, frames: readonly OrbitViewFrame[]): PhaseGroup[] {
  const frameOf = view.phases.map(
    (p, i) =>
      frames.find((f) => f.phases.includes(i)) ??
      frames.find((f) => f.central === p.central) ??
      null,
  );
  return [...frames, null]
    .map((frame) => ({
      frame,
      indices: frameOf.flatMap((f, i) => (f === frame ? [i] : [])),
    }))
    .filter((g) => g.indices.length > 0);
}

/** 見るフレーム: 選んだ区間のフレーム。選んでいなければ、描ける区間のある最初のフレーム */
export function frameOfPhase(
  view: OrbitView,
  frames: readonly OrbitViewFrame[],
  selected: number | null,
): OrbitViewFrame | undefined {
  return (
    (selected === null ? undefined : frames.find((f) => f.phases.includes(selected))) ??
    frames.find((f) => viewableIndices(view, f).length > 0) ??
    frames[0]
  );
}

/**
 * 再取得で区間の並びが変わったときの、描く区間（`enabled`）と時刻を動かす区間（`selected`）の引き継ぎ。
 * 区間の ID で新しい添字に対応づけ、なくなった・描けなくなった区間は外し、新しく描ける区間は描く側に加える。
 * `viewable` は新しい並びで描ける区間。
 */
export function reconcilePhases(
  prev: readonly OrbitViewPhase[],
  next: readonly OrbitViewPhase[],
  enabled: readonly number[],
  selected: number | null,
  viewable: readonly number[],
): { enabled: number[]; selected: number | null } {
  const moved = (i: number): number | undefined => {
    const id = prev[i]?.id;
    const j = next.findIndex((p) => p.id === id);
    return id === undefined || j < 0 ? undefined : j;
  };
  const known = new Set(prev.map((p) => p.id));
  const kept = enabled
    .map(moved)
    .filter((j): j is number => j !== undefined && viewable.includes(j));
  const fresh = viewable.filter((j) => !known.has(next[j]?.id ?? ""));
  const out = [...new Set([...kept, ...fresh])].sort((a, b) => a - b);
  // 時刻を動かしていた区間: 明示の選択がなければ描いている先頭。並びが変わっても同じ区間を追う
  const current = currentPhase(enabled, selected);
  const pick = current === null ? undefined : moved(current);
  if (pick === undefined || !out.includes(pick)) return { enabled: out, selected: null };
  // 明示の選択がなく、新しい並びでも先頭ならそのまま（先頭に従う）
  return { enabled: out, selected: selected === null && pick === out[0] ? null : pick };
}

/** 選んだ区間から決まる、描くフレーム・そのフレームの描く区間・時刻を動かす区間 */
export function shownPhase(
  view: OrbitView,
  frames: readonly OrbitViewFrame[],
  enabled: readonly number[],
  selected: number | null,
) {
  const frame = frameOfPhase(view, frames, selected);
  const drawn = enabled.filter((i) => frame?.phases.includes(i));
  return { frame, drawn, current: currentPhase(drawn, selected) };
}

interface Fetched {
  view: OrbitView;
  frames: readonly OrbitViewFrame[];
}

/**
 * 再取得の前（`prev`）の見方を、後（`next`）の並びに引き継ぐ。時刻を動かしていた区間を追い、それが無いとき（フレームの区間を
 * すべて外しているか、区間がなくなったとき）は、描いていなくても選んだ区間、次に同じ中心天体の区間を選んで、見ている中心天体を保つ。
 * `changed` は、時刻を動かす区間か中心天体が替わったか（時刻の操作を初めに戻す）。
 */
export function carryShown(
  prev: Fetched,
  next: Fetched,
  enabled: readonly number[],
  selected: number | null,
): { enabled: number[]; selected: number | null; changed: boolean } {
  const before = shownPhase(prev.view, prev.frames, enabled, selected);
  const viewable = next.frames.flatMap((f) => viewableIndices(next.view, f));
  const kept = reconcilePhases(
    prev.view.phases,
    next.view.phases,
    enabled,
    before.current,
    viewable,
  );
  const chosen = selected === null ? undefined : prev.view.phases[selected]?.id;
  const same = next.frames.find((f) => f.central === before.frame?.central);
  const inFrame = viewable.filter((i) => same?.phases.includes(i));
  const pick =
    (before.current === null ? null : kept.selected) ??
    viewable.find((i) => next.view.phases[i]?.id === chosen) ??
    inFrame.find((i) => kept.enabled.includes(i)) ??
    inFrame[0] ??
    null;
  const after = shownPhase(next.view, next.frames, kept.enabled, pick);
  const idOf = (view: OrbitView, i: number | null) => (i === null ? null : view.phases[i]?.id);
  return {
    enabled: kept.enabled,
    selected: pick,
    changed:
      idOf(prev.view, before.current) !== idOf(next.view, after.current) ||
      before.frame?.central !== after.frame?.central,
  };
}

/** 区間の切り替え。`enabled` に入れる・外す（描けない区間は入れない） */
export function togglePhase(
  enabled: readonly number[],
  index: number,
  viewable: readonly number[],
): number[] {
  if (enabled.includes(index)) return enabled.filter((i) => i !== index);
  if (!viewable.includes(index)) return [...enabled];
  return [...enabled, index].sort((a, b) => a - b);
}

/** 時刻を決める区間: 選んだ区間が描いていればそれ、外れていれば描いている最初の区間、無ければ null */
export function currentPhase(enabled: readonly number[], selected: number | null): number | null {
  if (selected !== null && enabled.includes(selected)) return selected;
  return enabled[0] ?? null;
}

/** ソート済みの時刻 `ts` で `t` を挟む添字 `i`（`ts[i] ≤ t ≤ ts[i+1]`）と、その間の位置の比 `f`（範囲の外は端に寄せる） */
export function bracket(ts: readonly number[], t: number): { i: number; f: number } {
  const last = ts.length - 1;
  if (last < 1 || t <= (ts[0] ?? 0)) return { i: 0, f: 0 };
  if (t >= (ts[last] ?? 0)) return { i: last - 1, f: 1 };
  let lo = 0;
  let hi = last;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if ((ts[mid] ?? 0) <= t) lo = mid;
    else hi = mid;
  }
  const a = ts[lo] ?? 0;
  const b = ts[hi] ?? a;
  return { i: lo, f: b > a ? (t - a) / (b - a) : 0 };
}

const lerp = (a: number, b: number, f: number) => a + (b - a) * f;

/** 3 次元の点の列の、時刻 `t` の位置（サンプルの間は線形補間。点が 1 つなら、その点） */
export function vecAt(ts: readonly number[], pts: readonly Vec3[], t: number): Vec3 | null {
  const first = pts[0];
  if (!first) return null;
  if (pts.length === 1) return first;
  const { i, f } = bracket(ts, t);
  const a = pts[i] ?? first;
  const b = pts[i + 1] ?? a;
  return [lerp(a[0], b[0], f), lerp(a[1], b[1], f), lerp(a[2], b[2], f)];
}

/** 経度・緯度の点の列の、時刻 `t` の位置（同じ線分の中なので、経度は折り返さずに線形補間） */
function lonLatAt(ts: readonly number[], pts: readonly LonLat[], t: number): LonLat | null {
  const first = pts[0];
  if (!first) return null;
  if (pts.length === 1) return first;
  const { i, f } = bracket(ts, t);
  const a = pts[i] ?? first;
  const b = pts[i + 1] ?? a;
  return [lerp(a[0], b[0], f), lerp(a[1], b[1], f)];
}

/**
 * 時刻 `from`〜`to` の間の線（両端はその時刻に補間した点、間はその区間のサンプル）。`from < to` でなければ空。
 * サンプルの時刻が昇順であることだけを使う。
 */
export function sliceByTime<P extends readonly number[]>(
  ts: readonly number[],
  pts: readonly P[],
  from: number,
  to: number,
  at: (ts: readonly number[], pts: readonly P[], t: number) => P | null,
): P[] {
  if (!(from < to) || ts.length === 0) return [];
  const start = at(ts, pts, from);
  const end = at(ts, pts, to);
  if (!start || !end) return [];
  const inside = pts.filter((_, i) => (ts[i] ?? 0) > from && (ts[i] ?? 0) < to);
  return [start, ...inside, end];
}

/** 位置の列（`path`）のうち、蝕の区間の線（区間ごと。umbra と penumbra を別々に返すので、色は呼び出し側が決める） */
export interface EclipseLine<P> {
  kind: OrbitViewEclipse["kind"];
  /** 中心天体でない天体の影か（月の周回での地球の影。色を分ける） */
  other: boolean;
  points: P[];
}

/** 区間 `phase` の蝕の区間を、3D の軌道の上の線にする */
export function eclipseLines3d(
  path: OrbitViewPath,
  eclipses: readonly OrbitViewEclipse[],
  phase: number,
  central: CentralBody,
): EclipseLine<Vec3>[] {
  const pts = path.position_m;
  return eclipses
    .filter((e) => e.phase === phase)
    .map((e) => ({
      kind: e.kind,
      other: e.caster !== central,
      points: sliceByTime(path.t_s, pts, e.start_s, e.end_s, vecAt),
    }))
    .filter((l) => l.points.length >= 2);
}

/** 描く区間 1 つの軌道 */
export interface PhasePath {
  index: number;
  path: OrbitViewPath;
  central: CentralBody;
}

/** 区間 `index` を、座標系に合わせた位置の列 `path` で描く（区間が無ければ空） */
export function phasePath(view: OrbitView, index: number, path: OrbitViewPath): PhasePath[] {
  const phase = view.phases[index];
  return phase ? [{ index, path, central: phase.central }] : [];
}

/**
 * 描く区間の軌道の層を作り、蝕の両端を補間してから軌道と同じ座標に写す。時刻を動かす区間 `current` のほかは控えめに描く
 * （`muted`）ことにし、`current` をほかの線に隠れないよう最後に置く。
 */
export function orbitLayers<P>(
  paths: readonly PhasePath[],
  eclipses: readonly OrbitViewEclipse[],
  transform: (points: readonly Vec3[]) => P[],
  current: number | null,
) {
  return currentLast(paths, current).map(({ index, path, central }) => ({
    index,
    muted: isMuted(index, current),
    tone: phaseTone(index),
    points: transform(path.position_m),
    eclipses: eclipseLines3d(path, eclipses, index, central).map((e) => ({
      ...e,
      points: transform(e.points),
    })),
  }));
}

/** 時刻を動かす区間でないので、細く淡く描くか */
export function isMuted(index: number, current: number | null): boolean {
  return current !== null && index !== current;
}

/** 並びはそのまま、時刻を動かす区間だけを最後（いちばん上）に置く */
export function currentLast<T extends { index: number }>(
  items: readonly T[],
  current: number | null,
): T[] {
  return [...items.filter((x) => x.index !== current), ...items.filter((x) => x.index === current)];
}

/** 区間 `phase` の蝕の区間を、地上軌跡の上の線にする（線分は日付変更線で分かれているので、線分ごとに切り出す） */
export function eclipseLinesTrack(
  track: OrbitViewGroundTrack,
  eclipses: readonly OrbitViewEclipse[],
  phase: number,
  central: CentralBody,
): EclipseLine<LonLat>[] {
  return eclipses
    .filter((e) => e.phase === phase)
    .flatMap((e) =>
      trackLinesBetween(track, e.start_s, e.end_s).map((points) => ({
        kind: e.kind,
        other: e.caster !== central,
        points,
      })),
    );
}

/** 日付変更線で分かれた各線分を、指定時刻の範囲で切り出す。 */
export function trackLinesBetween(
  track: OrbitViewGroundTrack,
  start: number,
  end: number,
): LonLat[][] {
  return track.segments.flatMap((seg, k) => {
    const ts = track.t_s[k] ?? [];
    if (ts.length !== seg.length) return [];
    const from = Math.max(start, ts[0] ?? start);
    const to = Math.min(end, ts[ts.length - 1] ?? end);
    const points = sliceByTime(ts, seg, from, to, lonLatAt);
    return points.length >= 2 ? [points] : [];
  });
}

/** 時刻 `t` の直下点（線分の中の時刻なら補間。線分の間の時刻は日付変更線の境の点で同じ時刻を持つ） */
export function subSatellitePoint(track: OrbitViewGroundTrack, t: number): LonLat | null {
  let nearest: { gap: number; point: LonLat } | null = null;
  for (let k = 0; k < track.segments.length; k++) {
    const seg = track.segments[k];
    const ts = track.t_s[k];
    if (!seg || !ts || ts.length !== seg.length || seg.length === 0) continue;
    const lo = ts[0] ?? 0;
    const hi = ts[ts.length - 1] ?? lo;
    if (t >= lo && t <= hi) return lonLatAt(ts, seg, t);
    // どの線分の中にも無い時刻（範囲の外）は、いちばん近い端に寄せる
    const gap = t < lo ? lo - t : t - hi;
    const end = lonLatAt(ts, seg, t < lo ? lo : hi);
    if (end && (!nearest || gap < nearest.gap)) nearest = { gap, point: end };
  }
  return nearest?.point ?? null;
}

/** 長さ 0 のベクトルは null、そうでなければ単位ベクトル（向きだけ描くのに使う） */
export function unit(v: Vec3): Vec3 | null {
  const n = Math.hypot(v[0], v[1], v[2]);
  return n > 0 ? [v[0] / n, v[1] / n, v[2] / n] : null;
}

/** フレームの天体のうち役割が `role` のもの（先頭） */
export function bodyOf(bodies: OrbitViewBodies | undefined, role: "central" | "sun") {
  return bodies?.bodies.find((b) => b.role === role);
}

/** フレームの天体（中心天体で引く） */
export function bodiesOf(view: OrbitView, frame: OrbitViewFrame): OrbitViewBodies | undefined {
  return view.bodies.find((b) => b.central === frame.central);
}

/** ミッションの時計の時刻 `missionT` の太陽の向き（単位ベクトル。太陽の位置の列が無ければ null） */
export function sunDirection(bodies: OrbitViewBodies | undefined, missionT: number): Vec3 | null {
  const path = bodyOf(bodies, "sun")?.path;
  if (!path) return null;
  const p = vecAt(path.t_s, path.position_m, missionT);
  return p ? unit(p) : null;
}

/** 区間の時刻 `t`（区間の始めからの秒）が、ある蝕の区間の中にあるか（太陽の矢印を薄くする） */
export function eclipseAt(
  eclipses: readonly OrbitViewEclipse[],
  phase: number,
  t: number,
): OrbitViewEclipse["kind"] | null {
  let found: OrbitViewEclipse["kind"] | null = null;
  for (const e of eclipses) {
    if (e.phase !== phase || t < e.start_s || t > e.end_s) continue;
    // 本影が半影より優先
    if (e.kind === "umbra") return "umbra";
    found = e.kind;
  }
  return found;
}

/** 中心天体でない天体の影の色（解析のグラフの帯 `shadowColor` と同じ） */
export const OTHER_SHADOW_TONE: Tone = "violet";

/** 影を作る天体 1 つと、その影の段 */
export interface Shadow {
  caster: CentralBody;
  kind: OrbitViewEclipse["kind"];
}

/** 区間 `phase` の時刻 `t` に入っている影を、影を作る天体ごとに 1 つずつ（同じ天体の中は `eclipseAt` の規則。中心天体が先） */
export function shadowsAt(view: OrbitView, phase: number, t: number): Shadow[] {
  return castersOf(view.eclipses, view.phases[phase]?.central).flatMap((caster) => {
    const own = view.eclipses.filter((e) => e.caster === caster);
    const kind = eclipseAt(own, phase, t);
    return kind ? [{ caster, kind }] : [];
  });
}

/** 中心天体が `central` の区間に現れる、中心天体のほかの影（天体と段の組。凡例に出す。本影が先） */
export function otherShadows(view: OrbitView, central: CentralBody): Shadow[] {
  const seen = view.eclipses.filter(
    (e) => e.caster !== central && view.phases[e.phase]?.central === central,
  );
  return castersOf(seen, central).flatMap((caster) =>
    (["umbra", "penumbra"] as const)
      .filter((kind) => seen.some((e) => e.caster === caster && e.kind === kind))
      .map((kind) => ({ caster, kind })),
  );
}

/** 蝕の区間に現れる影を作る天体（重なりなし。中心天体が先） */
function castersOf(
  eclipses: readonly OrbitViewEclipse[],
  central: CentralBody | undefined,
): CentralBody[] {
  const all = [...new Set(eclipses.map((e) => e.caster))];
  return [...all.filter((c) => c === central), ...all.filter((c) => c !== central)];
}

/** 描いている区間の軌道の広がり（中心天体の半径に対する、中心からの距離の最大。描画の大きさを決める） */
export function sceneExtent(view: OrbitView, enabled: readonly number[], radius: number): number {
  let max = radius;
  for (const i of enabled) {
    for (const p of view.phases[i]?.path?.position_m ?? []) {
      max = Math.max(max, Math.hypot(p[0], p[1], p[2]));
    }
  }
  return radius > 0 ? max / radius : 1;
}

/** 区間の時刻の幅（`path.span_s`。無ければ 0） */
export function spanOf(phase: OrbitViewPhase | undefined): number {
  return phase?.path?.span_s ?? 0;
}

/** 区間の時刻を、ミッションの時計に直す（始めの時刻を足すだけ。区間の始めが無ければ区間の時刻のまま） */
export function missionTime(phase: OrbitViewPhase | undefined, t: number): number {
  return (phase?.start_s ?? 0) + t;
}

/** 点の列を `k` 倍する（中心天体の半径で割って、半径を 1 とした図の座標にする。描画の大きさを揃えるだけ） */
export function scale3(points: readonly Vec3[], k: number): Vec3[] {
  return points.map((p) => [p[0] * k, p[1] * k, p[2] * k]);
}
