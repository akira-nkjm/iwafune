import { expect, it } from "vitest";
import { endNamesBox, placeLabels } from "./labels";

it("ラベルは平行な線・カード・先に置いたラベルと重ならない場所に置く", () => {
  const routes = new Map([
    [
      "CAN",
      [
        { x: 0, y: 0 },
        { x: 300, y: 0 },
      ],
    ],
    [
      "LVDS",
      [
        { x: 0, y: 20 },
        { x: 300, y: 20 },
      ],
    ],
    [
      "SPW",
      [
        { x: 200, y: -100 },
        { x: 200, y: 100 },
      ],
    ],
  ]);
  const cards = [{ x: 0, y: -40, width: 80, height: 80 }];
  const labels = new Map([
    ["CAN", "CAN"],
    ["LVDS", "LVDS"],
    ["SPW", "SpaceWire"],
  ]);
  const positions = placeLabels(routes, labels, cards);
  expect(positions.size).toBe(3);
  const boxes = cards.slice();
  for (const [id, p] of positions) {
    const width = Math.max(28, (labels.get(id)?.length ?? 0) * 8 + 8);
    const r = { x: p.x - width / 2, y: p.y - 8, width, height: 16 };
    expect(
      boxes.some(
        (b) =>
          r.x < b.x + b.width &&
          r.x + r.width > b.x &&
          r.y < b.y + b.height &&
          r.y + r.height > b.y,
      ),
    ).toBe(false);
    for (const pts of routes.values()) {
      const a = pts[0];
      const b = pts[1];
      if (!a || !b) throw new Error("segment");
      expect(
        Math.min(a.x, b.x) < r.x + r.width &&
          Math.max(a.x, b.x) > r.x &&
          Math.min(a.y, b.y) < r.y + r.height &&
          Math.max(a.y, b.y) > r.y,
      ).toBe(false);
    }
    boxes.push(r);
  }
});

const width = (text: string) => Math.max(28, text.length * 8 + 8);

it("縦線の左側の候補は、ラベルの半幅も左へ寄せて線をまたがない", () => {
  const routes = new Map([
    [
      "SPW",
      [
        { x: 200, y: -100 },
        { x: 200, y: 100 },
      ],
    ],
  ]);
  // 線の右側はカードでふさがれている
  const cards = [{ x: 200, y: -120, width: 300, height: 240 }];
  const at = placeLabels(routes, new Map([["SPW", "SpaceWire"]]), cards).get("SPW");
  if (!at) throw new Error("label not placed");
  expect(at.x + width("SpaceWire") / 2).toBeLessThanOrEqual(200);
});

it("どこに置いてもカードと重なるラベルは置かない（重ねて読めなくしない）", () => {
  const routes = new Map([
    [
      "CAN",
      [
        { x: 0, y: 0 },
        { x: 100, y: 0 },
      ],
    ],
  ]);
  const cards = [{ x: -200, y: -200, width: 600, height: 400 }];
  expect(placeLabels(routes, new Map([["CAN", "CAN"]]), cards).has("CAN")).toBe(false);
});

it("線のラベルは、まとめた線の端に縦に並ぶ端子の名前と重ならない", () => {
  const from = { x: 200, y: 0 };
  const to = { x: 200, y: 56 };
  const names = [
    endNamesBox(from, "bottom", ["SA_P1_IN", "SA_P2_IN"]),
    endNamesBox(to, "top", ["PWR1", "PWR2"]),
  ];
  const at = placeLabels(new Map([["SA", [from, to]]]), new Map([["SA", "×2"]]), names).get("SA");
  if (!at) throw new Error("label not placed");
  for (const b of names) {
    const apart =
      at.x + width("×2") / 2 <= b.x ||
      at.x - width("×2") / 2 >= b.x + b.width ||
      at.y + 8 <= b.y ||
      at.y - 8 >= b.y + b.height;
    expect(apart).toBe(true);
  }
});
