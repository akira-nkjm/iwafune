import type { DesignView, ViewNodePos } from "@/api/types";
import { sizeToSend, snap } from "../editing/saved";
import { type DiagramModel, viewIdOf } from "../model";
import { samePlace } from "./flow";

/** 描いているノードのもと: 表示モデルと、その設計の部品・位置・revision */
export interface Placed {
  model: DiagramModel | null;
  parts?: DesignView["parts"];
  /** 手で決めた位置（保存待ちの移動を含む） */
  saved?: ReadonlyMap<string, ViewNodePos>;
  /** 読んだ設計にある、手で決めた位置（保存待ちの移動を含まない） */
  stored?: ReadonlyMap<string, ViewNodePos>;
  revision?: string;
}

/** 動かし始めたノードのもとになった図と、そのとき描いていた大きさ（ノードの ID → 幅と高さ） */
export interface Grabbed extends Placed {
  sizes: ReadonlyMap<string, { width?: number; height?: number }>;
}

/**
 * `from` の図から動かし始めたノード `nodes` を、`to` の図を描いているときに離したときの、保存する位置と大きさ、付けて送る
 * revision。送らずに元へ戻すときは null。
 *
 * 位置は親からの相対なので、動かしている間に部品や図、動かしたノードかそれを囲む枠の位置が変わっていたら、始めたときの
 * revision を付けて弾かせる。ほかのカードの位置の保存などで設計を読み直しただけなら、表示モデル（useStableModel）も
 * 部品（TanStack Query は読み直しても中身が同じものを同じオブジェクトのまま残す）も同じままなので、いまの revision を付ける。
 * 設計から写す大きさは、いつも付ける revision の設計のものにする（別の設計の大きさで上書きしないように）
 */
export function dropped(
  from: Grabbed,
  to: Placed,
  nodes: readonly { id: string; position: { x: number; y: number } }[],
): { rows: ViewNodePos[]; revision: string | undefined } | null {
  const { model } = to;
  const same =
    model !== null &&
    from.model === model &&
    from.parts === to.parts &&
    nodes.every((n) => samePlace(model, n.id, from.saved, to.saved));
  // 設計は同じまま図だけが変わった（別の枠をたたんだなど）ときは、revision の検査では弾けない
  if (!same && from.revision === to.revision) return null;
  const base = same ? to : from;
  const folded = new Set(base.model?.cards.filter((c) => c.folded).map((c) => c.id));
  const rows = nodes.map((n) => {
    const id = viewIdOf(n.id);
    const drawn = from.sizes.get(n.id) ?? {};
    return {
      id,
      x: snap(n.position.x),
      y: snap(n.position.y),
      ...sizeToSend(drawn, folded.has(n.id), base.stored?.get(id), base.saved?.get(id)),
    };
  });
  return { rows, revision: base.revision };
}
