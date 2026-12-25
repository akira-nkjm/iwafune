import { endNames } from "../model";
import type { Box, Pt, Side } from "./geometry";

/**
 * 線のラベル（プロトコル名）を、線の脇の空いた場所に置く。カード・枠の見出し・先に置いたラベル・どの線とも
 * 重ならない場所を、始点に近い区間から順に探す（線の上に重ねると線が読めず、カードや見出しの上では文字が読めない）。
 */
/** 線からラベルの中心までの距離の候補 [px]（近い順） */
const OFFSETS = [18, -18, 32, -32];
/** 区間のどこに置くかの候補（区間の長さに対する割合。中ほどを優先） */
const ALONG = [0.5, 0.25, 0.75];
/** ALONG に空きが無いときに試す、その間と端の近く */
const ALONG_MORE = [0.375, 0.625, 0.125, 0.875];

/** 中心 `at` に置いた線のラベルが占める箱（等幅の文字の幅のおよその見積もり） */
export function labelBox(at: Pt, text: string): Box {
  const width = Math.max(28, text.length * 8 + 8);
  const height = 16;
  return { x: at.x - width / 2, y: at.y - height / 2, width, height };
}

/** 2 つの箱が重なるか（縁が接するだけなら重ならない） */
export const overlaps = (r: Box, b: Box): boolean =>
  r.x < b.x + b.width && r.x + r.width > b.x && r.y < b.y + b.height && r.y + r.height > b.y;

export function placeLabels(
  routes: ReadonlyMap<string, Pt[]>,
  labels: ReadonlyMap<string, string>,
  cards: Box[],
): Map<string, Pt> {
  const occupied = [...cards];
  const out = new Map<string, Pt>();
  const segments = [...routes.values()].flatMap((pts) =>
    pts.slice(1).map((p, i) => ({ a: pts[i] as Pt, b: p })),
  );
  for (const [id, text] of labels) {
    const pts = routes.get(id) ?? [];
    const rect = (c: Pt): Box => labelBox(c, text);
    const { width } = rect({ x: 0, y: 0 });
    const crossesLine = (r: Box) =>
      segments.some(
        ({ a, b }) =>
          Math.min(a.x, b.x) < r.x + r.width &&
          Math.max(a.x, b.x) > r.x &&
          Math.min(a.y, b.y) < r.y + r.height &&
          Math.max(a.y, b.y) > r.y,
      );
    // 線の脇の候補（始点に近い区間から。区間の `along` の割合の位置で、上下・左右に少しずつ離す）
    const beside = (along: readonly number[]) =>
      pts.slice(1).flatMap((b, i) => {
        const a = pts[i] as Pt;
        return along.flatMap((t) =>
          OFFSETS.map((offset) => ({
            x: a.x + (b.x - a.x) * t + (a.x === b.x ? Math.sign(offset) * (width / 2) + offset : 0),
            y: a.y + (b.y - a.y) * t + (a.y === b.y ? offset : 0),
          })),
        );
      });
    const candidates = [...beside(ALONG), ...beside(ALONG_MORE)];
    // まずどの線とも重ならない場所、無ければ線とは重なってもよい場所（カード・見出し・ラベルとは重ねない）
    const fits = (c: Pt, avoidLines: boolean) =>
      !occupied.some((b) => overlaps(rect(c), b)) && !(avoidLines && crossesLine(rect(c)));
    // どれもカード・見出し・先のラベルと重なるなら置かない（重ねると文字が読めない。ラベルの無い線として描く）
    const at = candidates.find((c) => fits(c, true)) ?? candidates.find((c) => fits(c, false));
    if (!at) continue;
    occupied.push(rect(at));
    out.set(id, at);
  }
  return out;
}

/** 端子の名前の 1 文字の幅と 1 行の高さ [px]（等幅 9.5px、行間なし。canvas/RoutedEdge.tsx） */
const NAME_CHAR = 6;
const NAME_LINE = 9.5;

/** 経路の端 `at` から次の点 `next` への向き = 線が出るカードの側 */
export const sideOfEnd = (at: Pt, next: Pt): Side =>
  at.x === next.x ? (next.y > at.y ? "bottom" : "top") : next.x > at.x ? "right" : "left";

/** 端子の名前を縦に並べた大きさ [px]（線とカードからの離れを含む） */
export const namesSize = (names: readonly string[]) => ({
  width: Math.max(...names.map((n) => n.length)) * NAME_CHAR + 8,
  height: names.length * NAME_LINE + 2,
});

/**
 * 線の端に書く端子の名前が占める箱（まとめた線は複数。置く向きは RoutedEdge の END_LABEL と同じ: 縦に並べて、上下の側は線の右、
 * 左右の側は線の上）。線のラベルがこの上に重ならないよう、`placeLabels` で避ける。
 */
export function endNamesBox(at: Pt, side: Side, names: readonly string[]): Box {
  const { width, height } = namesSize(names);
  return {
    x: side === "left" ? at.x - width : at.x + 4,
    y: side === "bottom" ? at.y + 2 : at.y - height,
    width: width - 4,
    height: height - 2,
  };
}

/** `edges` の両端に書く端子の名前の箱（まとめた線は縦に並んだ名前の全体で 1 つ。同じ端子から出る線の同じ箱は 1 つ） */
export function endNameBoxes(
  edges: readonly { id: string; sourceLabel?: string | null; targetLabel?: string | null }[],
  routes: ReadonlyMap<string, Pt[]>,
): Box[] {
  const boxes = edges.flatMap((e) => {
    const pts = routes.get(e.id) ?? [];
    return (
      [
        [e.sourceLabel, pts[0], pts[1]],
        [e.targetLabel, pts.at(-1), pts.at(-2)],
      ] as const
    ).flatMap(([label, at, next]) =>
      label && at && next ? [endNamesBox(at, sideOfEnd(at, next), endNames(label))] : [],
    );
  });
  return [...new Map(boxes.map((b) => [`${b.x},${b.y},${b.width},${b.height}`, b])).values()];
}
