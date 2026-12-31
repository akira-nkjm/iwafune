import type {
  OrbitView,
  OrbitViewFrame,
  OrbitViewPhase,
  OrbitViewRotatingFrame,
} from "@/api/types";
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
  path: {
    t_s: T,
    position_m: POSITIONS,
    ecliptic_m: null,
    span_s: 4000,
    repeats: true,
    coarse_turn: null,
    revolution_s: 4000,
    revolution_starts_s: [0],
  },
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
  readouts: {
    dates: [
      "2031-05-02T00:00:00Z",
      "2031-05-02T00:16:40Z",
      "2031-05-02T00:33:20Z",
      "2031-05-02T00:50:00Z",
      "2031-05-02T01:06:40Z",
    ],
    altitude: ["620 km", "625 km", "630 km", "625 km", "620 km"],
    distances: null,
  },
  earth_overlay: {
    rotation_rad: [6.2, 6.3, 6.4, 6.5, 6.6],
    visibility_error: null,
    visibility: [
      {
        station_id: "GS1",
        total_visible: qv(400, "s", "Time"),
        intervals: [{ start_s: 1400, end_s: 1800, max_elevation: qv(45, "deg", "Angle") }],
      },
    ],
    map_units_per_deg: 4,
    footprints: [
      {
        station_ids: ["GS1"],
        radius_rad: [0.1, 0.2, 0.3, 0.4, 0.5],
        map_outline: [
          "M400 0l1 2",
          "M600 80l1 2",
          "M-600 40l1 2",
          "M-500 -20l1 2",
          "M-400 -80l1 2",
        ],
      },
    ],
  },
  earth_sight: null,
  maneuvers: [],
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
  readouts: null,
  earth_overlay: null,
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
  undated_maneuvers: [],
  rotating_frames: [],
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
      latitude: qv(35, "deg", "Angle"),
      longitude: qv(139, "deg", "Angle"),
      position_ecef_m: [-3_957_793, 3_440_259, 3_641_977],
      altitude: qv(0, "m", "Length"),
      min_elevation: qv(5, "deg", "Angle"),
      min_elevation_deg: 5,
    },
  ],
  // 折れ線 2 本（線分は 2 + 1 本）
  coastline: [
    [
      [0, 0],
      [90, 0],
      [90, 45],
    ],
    [
      [-180, 60],
      [-170, 62],
    ],
  ],
  coastline_unit_sphere: [
    [
      [1, 0, 0],
      [0, 1, 0],
      [0, 0.6, 0.8],
    ],
    [
      [-0.5, 0, 0.86603],
      [-0.46234, -0.08152, 0.88295],
    ],
  ],
  limits: {
    max_points: 720,
    base_intervals: 180,
    max_turn_deg: 3,
    many_turn_max_points: 8000,
    many_turn_deg: 6,
    body_points: 64,
  },
};

/** 日心の遷移（地球 → 火星の巡航）の図のための値。1 AU = 1.5e11 m。区間は始め 100000 s・期間 1e6 s（ミッションの時計） */
const AU = 1.5e11;
const CRUISE_T = [0, 250_000, 500_000, 750_000, 1_000_000];
/** 黄道の座標: 動径が 1.0 → 1.52 AU、角度が 0 → 135° の弧（5 点） */
const CRUISE_ECLIPTIC: [number, number, number][] = CRUISE_T.map((_, k) => {
  const f = k / 4;
  const r = AU * (1 + 0.52 * f);
  const a = (135 * f * Math.PI) / 180;
  return [r * Math.cos(a), r * Math.sin(a), 0];
});
const cruisePhase: OrbitViewPhase = {
  ...earthPhase,
  id: "CRUISE",
  name: "Cruise",
  kind: "transfer",
  central: "sun",
  start: "2031-05-03T03:46:40Z",
  end: "2031-05-14T17:33:20Z",
  start_s: 100_000,
  end_s: 1_100_000,
  duration: { ...qv(12, "d", "Time", 1_000_000), display: "12 d" },
  span_basis: "one_cycle",
  period: null,
  altitude: null,
  sun_distance: {
    min: { ...qv(1, "AU", "Length", AU), display: "1 AU" },
    max: { ...qv(1.52, "AU", "Length", 1.52 * AU), display: "1.52 AU" },
  },
  // 赤道の座標は図には使わない（黄道の座標と同じ長さの列であればよい）
  path: {
    t_s: CRUISE_T,
    position_m: CRUISE_ECLIPTIC,
    ecliptic_m: CRUISE_ECLIPTIC,
    span_s: 1_000_000,
    repeats: false,
    coarse_turn: null,
    revolution_s: null,
    revolution_starts_s: [0],
  },
  ground_track: null,
  earth_overlay: null,
  // 始めの 100000 s は地球が太陽に隠れる
  earth_sight: {
    hidden: [
      {
        start_s: 0,
        end_s: 100_000,
        start: "2031-05-03T03:46:40Z",
        end: "2031-05-04T07:33:20Z",
        duration: { ...qv(1.16, "d", "Time", 100_000), display: "1.16 d" },
      },
    ],
  },
  readouts: {
    dates: [
      "2031-05-03T03:46:40Z",
      "2031-05-06T01:13:20Z",
      "2031-05-08T22:40:00Z",
      "2031-05-11T20:06:40Z",
      "2031-05-14T17:33:20Z",
    ],
    altitude: null,
    distances: {
      sun: ["1 AU", "1.13 AU", "1.26 AU", "1.39 AU", "1.52 AU"],
      earth: ["1 Mm", "0.5 AU", "1 AU", "1.5 AU", "2 AU"],
      light_time: ["3.34 ms", "4.17 min", "8.34 min", "12.5 min", "16.7 min"],
      earth_range: {
        min: { ...qv(1, "Mm", "Length", 1e6), display: "1 Mm" },
        max: { ...qv(2, "AU", "Length", 3e11), display: "2 AU" },
      },
      light_time_range: {
        min: { ...qv(3.34, "ms", "Time", 0.00334), display: "3.34 ms" },
        max: { ...qv(16.7, "min", "Time", 1001), display: "16.7 min" },
      },
    },
  },
  maneuvers: [
    {
      id: "MARS_TRANSFER",
      name: "Mars transfer",
      delta_v: { ...qv(3.6, "km/s", "Velocity", 3600), display: "3.6 km/s" },
    },
  ],
};

const sunFrame: OrbitViewFrame = {
  central: "sun",
  name: { label: "太陽", label_en: "Sun" },
  views: ["space", "ecliptic"],
  phases: [1],
};

/** 惑星の軌道の輪: 動径 `r`、4 分の 1 周ごとの 5 点で 1 周（ミッションの時計。始めは区間の始め） */
function planetBody(
  body: "earth" | "mars",
  label: [string, string],
  r: number,
  radius: number,
): OrbitView["bodies"][number]["bodies"][number] {
  const ring: [number, number, number][] = [0, 1, 2, 3, 4].map((k) => [
    r * Math.cos((k * Math.PI) / 2),
    r * Math.sin((k * Math.PI) / 2),
    0,
  ]);
  return {
    body,
    name: { label: label[0], label_en: label[1] },
    role: "other",
    radius: qv(radius / 1000, "km", "Length", radius),
    path: {
      t_s: [0, 1, 2, 3, 4].map((k) => 100_000 + k * 2_000_000),
      position_m: ring,
      ecliptic_m: ring,
    },
  };
}

const sunBodies: OrbitView["bodies"][number] = {
  central: "sun",
  bodies: [
    {
      body: "sun",
      name: { label: "太陽", label_en: "Sun" },
      role: "central",
      radius: qv(696_000, "km", "Length", 696_000_000),
      path: null,
    },
    planetBody("earth", ["地球", "Earth"], AU, 6_400_000),
    planetBody("mars", ["火星", "Mars"], 1.52 * AU, 3_400_000),
  ],
};

const cruiseEvents: OrbitView["events"] = [
  {
    id: "MARS_TRANSFER",
    name: "Mars transfer",
    kind: "maneuver",
    epoch: "2031-05-03T03:46:40Z",
    t_s: 100_000,
    phase: 1,
    body: "earth",
    body_name: { label: "地球", label_en: "Earth" },
    central: "sun",
    position_m: CRUISE_ECLIPTIC[0] ?? null,
    ecliptic_m: CRUISE_ECLIPTIC[0] ?? null,
  },
  {
    id: "MARS_TRANSFER",
    name: "Mars transfer",
    kind: "arrival",
    epoch: "2031-05-14T17:33:20Z",
    t_s: 1_100_000,
    phase: 1,
    body: "mars",
    body_name: { label: "火星", label_en: "Mars" },
    central: "sun",
    position_m: CRUISE_ECLIPTIC[4] ?? null,
    ecliptic_m: CRUISE_ECLIPTIC[4] ?? null,
  },
];

/** 日心のフレームだけを持つ見え方（日心の遷移 1 区間。太陽・地球・火星の輪、出発と到着の印） */
export const heliocentricFixture: OrbitView = {
  ...orbitViewFixture,
  frames: [{ ...sunFrame, phases: [0] }],
  phases: [cruisePhase],
  eclipses: [],
  events: cruiseEvents.map((e) => ({ ...e, phase: 0 })),
  bodies: [sunBodies],
  stations: [],
};

/** 地球まわりの区間と日心の遷移の両方を持つ見え方（フレームの切り替え: 地球 [0] と 太陽 [1]） */
export const helioMissionFixture: OrbitView = {
  ...orbitViewFixture,
  frames: [{ ...earthFrame, phases: [0] }, sunFrame],
  phases: [earthPhase, cruisePhase],
  events: cruiseEvents,
  bodies: [...orbitViewFixture.bodies, sunBodies],
};

/** 回転座標系（太陽–地球。原点は地球）を 1 つ持つ見え方。位置の列は円軌道の点を 90° 回したもの（x → −y、y → x）、
 *  太陽は −x の遠く、月の輪は半径 3.8e8 m の円、印は 1 つ（区間 0） */
const rotated = POSITIONS.map(([x, y, z]): [number, number, number] => [-y, x, z]);
const moonRing: [number, number, number][] = [
  [3.8e8, 0, 0],
  [0, 3.8e8, 0],
  [-3.8e8, 0, 0],
  [0, -3.8e8, 0],
  [3.8e8, 0, 0],
];
export const sunEarthFrame: OrbitViewRotatingFrame = {
  primary: "sun",
  secondary: "earth",
  origin: "earth",
  name: { label: "太陽–地球 回転座標系", label_en: "Sun–Earth rotating frame" },
  phases: [
    {
      phase: 0,
      position_m: rotated,
      one_period_only: true,
      // 区間（4000 s）の間に、月が −y から +x へ動く（輪とは別の列）
      companions: [
        {
          body: "moon",
          t_s: [0, 4000],
          position_m: [
            [0, -3.8e8, 0],
            [3.8e8, 0, 0],
          ],
        },
      ],
    },
  ],
  marks: [{ event: 0, position_m: [2_000_000, 1_000_000, 0] }],
  bodies: [
    {
      body: "earth",
      name: { label: "地球", label_en: "Earth" },
      role: "origin",
      radius: qv(6400, "km", "Length", 6_400_000),
      path: null,
    },
    {
      body: "sun",
      name: { label: "太陽", label_en: "Sun" },
      role: "partner",
      radius: qv(696_000, "km", "Length", 696_000_000),
      path: {
        t_s: [0, 10_000],
        position_m: [
          [-1.5e11, 0, 0],
          [-1.5e11, 0, 0],
        ],
        ecliptic_m: null,
      },
    },
    {
      body: "moon",
      name: { label: "月", label_en: "Moon" },
      role: "companion",
      radius: qv(1737, "km", "Length", 1_737_000),
      path: { t_s: [0, 2500, 5000, 7500, 10_000], position_m: moonRing, ecliptic_m: null },
    },
  ],
};

export const rotatingFixture: OrbitView = {
  ...orbitViewFixture,
  events: [
    {
      id: "BURN",
      name: "Departure burn",
      kind: "maneuver",
      epoch: "2031-05-02T00:10:00Z",
      t_s: 600,
      phase: 0,
      body: "earth",
      body_name: { label: "地球", label_en: "Earth" },
      central: "earth",
      position_m: [R, 0, 0],
      ecliptic_m: null,
    },
  ],
  rotating_frames: [sunEarthFrame],
};

/** 月を回る軌道で、地球の影（半影と本影）の中に月の影が入るもの（月食）。軌道と月の影の時刻は `orbitViewFixture` のまま */
export const lunarFixture: OrbitView = {
  ...orbitViewFixture,
  frames: [{ ...earthFrame, central: "moon", name: { label: "月", label_en: "Moon" } }],
  phases: [{ ...earthPhase, central: "moon" }],
  eclipses: [
    ...orbitViewFixture.eclipses.map((e) => ({
      ...e,
      start_s: e.kind === "umbra" ? 1000 : 0,
      end_s: e.kind === "umbra" ? 3000 : 3500,
    })),
    ...orbitViewFixture.eclipses.map((e) => ({ ...e, caster: "moon" as const })),
  ],
  bodies: orbitViewFixture.bodies.map((b) => ({ ...b, central: "moon" as const })),
  stations: [],
};
