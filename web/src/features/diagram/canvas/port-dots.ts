import { type Edge, Position } from "@xyflow/react";
import { anchorOf, type Pt, type Side, type Size } from "../layout/geometry";
import { endNamesBox } from "../layout/labels";
import { type DiagramCard, endNames, portId } from "../model";

/** まとめた線の端 1 つ: つながるハンドルと、そこに並ぶ名前（上から） */
export interface NamedEnd {
  handle: string;
  names: string[];
}

/** ふだんは点を描かないポートの、つなぐドラッグの間だけ出す点（カードの左上からの相対） */
export interface PortDot extends Pt {
  id: string;
  port: string;
  side: Side;
}

export const SIDE_POSITION = {
  left: Position.Left,
  right: Position.Right,
  top: Position.Top,
  bottom: Position.Bottom,
} as const;

/** 線かカードの縁から点の中心までの離れ [px] */
const APART = 7;

/** カード（ノード ID）→ そのカードにつながる、名前が 2 つ以上並ぶ線の端 */
export function namedEnds(edges: readonly Edge[]): Map<string, NamedEnd[]> {
  const out = new Map<string, NamedEnd[]>();
  const add = (node: string, handle: string | null | undefined, label: unknown) => {
    const names = typeof label === "string" ? endNames(label) : [];
    if (handle && names.length > 1) out.set(node, [...(out.get(node) ?? []), { handle, names }]);
  };
  for (const e of edges) {
    add(e.source, e.sourceHandle, e.data?.sourceLabel);
    add(e.target, e.targetHandle, e.data?.targetLabel);
  }
  return out;
}

/** `lines` が続けて並ぶ、名前の列の行（無ければ -1） */
const rowOf = (names: readonly string[], lines: readonly string[]) =>
  names.findIndex((_, i) => lines.every((line, k) => names[i + k] === line));

/**
 * まとめた線に入っていて点を描かないポートの点の位置（カードの左上からの相対）。線の端に縦に並ぶ名前の、自分の行の高さに置く: 左右の側は
 * カードの縁のすぐ内側、上下の側は線をはさんで名前の反対側。`handles` はカードが描くハンドルの位置。
 */
export function bundledDots(
  card: Pick<DiagramCard, "id" | "bundled">,
  ends: readonly NamedEnd[],
  handles: ReadonlyMap<string, Pt & { side: Side }>,
): PortDot[] {
  return (card.bundled ?? []).flatMap((port) => {
    // 手で書いた設計のポート名は「,」を含むことがあり、線の端では何行かに分かれる。続く行をまとめて探す
    const lines = endNames(port);
    const end = ends.find((e) => rowOf(e.names, lines) >= 0 && handles.has(e.handle));
    const at = end && handles.get(end.handle);
    if (!end || !at) return [];
    const box = endNamesBox(anchorOf(at, at.side), at.side, end.names);
    const y =
      box.y + (box.height * (rowOf(end.names, lines) + lines.length / 2)) / end.names.length;
    const x = at.x + (at.side === "left" ? APART : -APART);
    return [{ id: portId(card.id, port), port, side: at.side, x, y }];
  });
}

/** カードの 4 つの側の、`count` 個のうち `index` 番目の端子の位置（側だけを手で選んだ線の端） */
export function spotOnSide(side: Side, index: number, count: number, size: Size): Pt {
  const share = (index + 1) / (count + 1);
  return {
    x: side === "left" ? 0 : side === "right" ? size.width : size.width * share,
    y: side === "top" ? 0 : side === "bottom" ? size.height : size.height * share,
  };
}
