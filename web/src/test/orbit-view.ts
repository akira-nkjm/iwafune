import type { OrbitView, OrbitViewFrame, OrbitViewPhase } from "@/api/types";
import { qv } from "./fixture";

/** 円軌道（半径 7000 km、XY 平面）の 5 点。区間の始めからの時刻は 0〜4000 s */
const R = 7_000_000;
const T = [0, 1000, 2000, 3000, 4000];
const POSITIONS: [number, number, number][] = [
  [R, 0, 0],
  [0, R, 0],
  [-R, 0, 0],
  [0, -R, 0],
  [R, 0, 0],
];

/** 描ける区間（円軌道 1 周、地上軌跡は日付変更線をまたぐ） */
export const earthPhase: OrbitViewPhase = {
  id: "LEOP",
  name: "Early orbit",
  orbit_label: null,
  kind: "orbit",
  central: "earth",
  start: "2031-05-02T00:00:00Z",
  end: "2031-05-02T01:07:20Z",
  start_s: 0,
  end_s: 4000,
  duration: { ...qv(67, "min", "Time", 4000), display: "67 min" },
  span_basis: "one_cycle",
  period: { ...qv(67, "min", "Time", 4000), display: "67 min" },
  altitude: {
    min: { ...qv(620, "km", "Length", 620_000), display: "620 km" },
    max: { ...qv(630, "km", "Length", 630_000), display: "630 km" },
  },
  sun_distance: null,
  path: { t_s: T, position_m: POSITIONS, ecliptic_m: null, span_s: 4000, repeats: true },
  // 経度は東向きに進み、1000〜2000 s の間に ±180° をまたぐ（境の点は同じ時刻 1500 s）
  ground_track: {
    segments: [
      [
        [100, 0],
        [150, 20],
        [180, 30],
      ],
      [
        [-180, 30],
        [-150, 10],
        [-100, -20],
      ],
      [[-100, -20]],
    ],
    t_s: [[0, 1000, 1500], [1500, 2000, 4000], [4000]],
  },
  missing: [],
  error: null,
};

/** 描けない区間: 軌道を作れなかった（不足入力）。ID と名前は表示のため */
const missing: OrbitViewPhase = {
  ...earthPhase,
  id: "CRUISE",
  name: "Cruise",
  start: null,
  end: null,
  start_s: null,
  end_s: null,
  duration: null,
  period: null,
  altitude: null,
  path: null,
  ground_track: null,
  missing: [
    {
      part: null,
      path: "conditions.orbit.altitude",
      target: null,
      reason: "the altitude of the orbit",
      fixes: [],
    },
  ],
};

/** 描けない区間: 軌道は作れたがサンプルを取れなかった */
const failed: OrbitViewPhase = {
  ...missing,
  id: "DECAY",
  name: "Decay",
  missing: [],
  error: "The propagation failed.",
};

/** 地球のまわりの 1 区間（描ける）と、描けない 2 区間（不足入力・サンプルの失敗）。蝕は本影・半影が 1 つずつ */
export const earthFrame: OrbitViewFrame = {
  central: "earth",
  name: { label: "地球", label_en: "Earth" },
  views: ["space", "ground_track"],
  phases: [0, 1, 2],
};

export const orbitViewFixture: OrbitView = {
  epoch: "2031-05-02T00:00:00Z",
  frames: [earthFrame],
  phases: [earthPhase, missing, failed],
  eclipses: [
    {
      phase: 0,
      caster: "earth",
      kind: "penumbra",
      start_s: 1200,
      end_s: 1500,
      start: "2031-05-02T00:20:00Z",
      end: "2031-05-02T00:25:00Z",
      duration: qv(5, "min", "Time", 300),
    },
    {
      phase: 0,
      caster: "earth",
      kind: "umbra",
      start_s: 1500,
      end_s: 2500,
      start: "2031-05-02T00:25:00Z",
      end: "2031-05-02T00:41:40Z",
      duration: qv(17, "min", "Time", 1000),
    },
  ],
  events: [],
  bodies: [
    {
      central: "earth",
      bodies: [
        {
          body: "earth",
          name: { label: "地球", label_en: "Earth" },
          role: "central",
          radius: qv(6400, "km", "Length", 6_400_000),
          path: null,
        },
        {
          body: "sun",
          name: { label: "太陽", label_en: "Sun" },
          role: "sun",
          radius: qv(696_000, "km", "Length", 696_000_000),
          path: {
            t_s: [0, 10_000],
            position_m: [
              [1.5e11, 0, 0],
              [0, 1.5e11, 0],
            ],
            ecliptic_m: null,
          },
        },
      ],
    },
  ],
  stations: [
    {
      id: "GS1",
      name: "Ground One",
      latitude_deg: 35,
      longitude_deg: 139,
      altitude: qv(0, "m", "Length"),
      min_elevation: qv(5, "deg", "Angle"),
      min_elevation_deg: 5,
    },
  ],
  limits: { max_points: 720, base_intervals: 180, max_turn_deg: 3, body_points: 64 },
};

/** 日心のフレームだけを持つ見え方（日心の表示はまだない旨の空の表示を確かめる） */
export const heliocentricFixture: OrbitView = {
  ...orbitViewFixture,
  frames: [
    {
      central: "sun",
      name: { label: "太陽", label_en: "Sun" },
      views: ["space", "ecliptic"],
      phases: [0],
    },
  ],
  phases: [{ ...earthPhase, central: "sun" }],
};
