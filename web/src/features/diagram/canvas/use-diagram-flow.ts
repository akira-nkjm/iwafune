import { type Edge, type Node, useEdgesState, useNodesState } from "@xyflow/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { useApplying } from "@/api/ops";
import type { DesignView, System, ViewNodePos, ViewPortSide } from "@/api/types";
import { getT, useLang } from "@/i18n";
import {
  currentMoves,
  type SentMove,
  savedLayout,
  savedView,
  snap,
  withMoves,
} from "../editing/saved";
import { useViewEdits, VIEW } from "../editing/view-edits";
import type { DiagramLayout } from "../layout/geometry";
import { drawLayout, type LayoutPlan } from "../layout/layout";
import { SupersededError } from "../layout/plan-service";
import { diagramPlans } from "../layout/plans";
import { buildModel, type DiagramModel, viewIdOf } from "../model";
import { LAYERS, type Layer } from "../power";
import { withAttachment } from "./attachments";
import type { Attachment } from "./CardNode";
import { flowEdges, flowNodes, samePlace } from "./flow";
import { namedEnds } from "./port-dots";

/**
 * React Flow のハンドル ID。手で側を選んだ端は `ポート@側`、位置まで決めた端は `ポート@側@位置`
 * （カードはその位置に端子を描く。CardNode）。手で決めていなければポートの ID のまま。
 */
function handleOf(
  base: string | null | undefined,
  side: ViewPortSide | null | undefined,
  offset: number | null | undefined,
): string | null | undefined {
  if (!base || !side) return base;
  return offset == null ? `${base}@${side}` : `${base}@${side}@${offset}`;
}

/** 位置を決めるときに使う層（全部）。表示する層を切り替えてもカードの位置が変わらないように */
const ALL_LAYERS: ReadonlySet<Layer> = new Set(LAYERS);

/** 中身が同じ表示モデルは同じものとして扱う（設計を読み直すたびに新しいオブジェクトになるため） */
function useStableModel(built: DiagramModel | null): DiagramModel | null {
  const key = useMemo(() => (built ? JSON.stringify(built) : ""), [built]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: built の中身は key で見る
  return useMemo(() => built, [key]);
}

/**
 * 表示モデルと自動配置。位置（枠・カード・端子）は全部の層の線を入れた表示モデルで決め（planLayout）、表示する
 * 層の線だけをその上に引く（drawLayout）。層を切り替えても位置は変わらず、線を引き直すだけ。位置の探索は軽くないので
 * 描画のあとに回す。探している間は前の図を返し（`pending`）、最初の 1 回だけ layout が null（画面はスケルトン）。
 * 位置や線の経路を保存して設計を読み直しても、
 * 表示モデルの中身が同じなら探索し直さない。
 */
export function useDiagramModel(
  d: DesignView | undefined,
  layers: ReadonlySet<Layer>,
  merge: boolean,
  hiddenSystems: ReadonlySet<System>,
  foldedGroups: ReadonlySet<string>,
) {
  const lang = useLang();
  const model = useStableModel(
    useMemo(
      () =>
        d
          ? buildModel(d, { layers, mergeSiblings: merge, lang, hiddenSystems, foldedGroups })
          : null,
      [d, layers, merge, lang, hiddenSystems, foldedGroups],
    ),
  );
  const full = useStableModel(
    useMemo(
      () =>
        d
          ? buildModel(d, {
              layers: ALL_LAYERS,
              mergeSiblings: merge,
              lang,
              hiddenSystems,
              foldedGroups,
            })
          : null,
      [d, merge, lang, hiddenSystems, foldedGroups],
    ),
  );
  const [plan, setPlan] = useState<{ full: DiagramModel; plan: LayoutPlan } | null>(null);
  const [failed, setFailed] = useState<{ full: DiagramModel; message: string } | null>(null);
  // 計算し直す（失敗のあとの再試行）
  const [attempt, setAttempt] = useState(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: attempt は再試行のためだけに依存に入れる
  useEffect(() => {
    if (!full) return;
    let live = true;
    // 位置の計算はワーカーで行う（主スレッドを止めない）。同じ入力の結果は残してあり、あればすぐ返る
    diagramPlans.plan(full).then(
      (done) => {
        if (!live) return;
        setFailed(null);
        setPlan({ full, plan: done });
      },
      (e: unknown) => {
        if (!live || e instanceof SupersededError) return;
        setFailed({ full, message: e instanceof Error ? e.message : String(e) });
      },
    );
    return () => {
      live = false;
    };
  }, [full, attempt]);
  const layout = useMemo(
    () => (plan && model && plan.full === full ? drawLayout(plan.plan, model) : null),
    [plan, model, full],
  );
  // 位置を探し直している間は、前にできた図（表示モデルと配置の組）をそのまま出す。図を消してスケルトンに戻すと、
  // 表示を切り替えるたびに作り直したように見えるため。まだ一度もできていない最初だけ null（画面はスケルトン）
  const last = useRef<{
    design: DesignView | undefined;
    model: DiagramModel;
    layout: DiagramLayout;
  } | null>(null);
  const fresh = model !== null && layout !== null;
  const shown = fresh ? { design: d, model, layout } : last.current;
  useEffect(() => {
    if (model && layout) last.current = { design: d, model, layout };
  }, [d, model, layout]);
  // 失敗は、いまの入力についてのものだけ出す（別の入力に替わったら、新しい計算の結果を待つ）
  const error = failed && failed.full === full ? { message: failed.message } : null;
  return {
    /** 出している図のもとの設計（位置を探し直している間は、前の図のもの） */
    design: shown ? shown.design : d,
    model: shown?.model ?? model,
    layout: shown?.layout ?? null,
    /** 前の図を出したまま、新しい位置を探している */
    pending: !fresh && shown !== null && error === null,
    /** 位置の計算に失敗した（再試行は `retry`） */
    error,
    retry: () => {
      setFailed(null);
      setAttempt((n) => n + 1);
    },
  };
}

/**
 * 位置と枠の大きさを view/electrical.toml に保存する（set_view_layout。元に戻せる。api/history.ts）。
 * 描いている設計 `d` の revision を付けて送るので、そのあと設計が変わっていれば弾かれる
 */
function usePersistLayout(d: DesignView | undefined) {
  const { send } = useViewEdits();
  const revision = d?.project.revision;
  return useCallback(
    (
      rows: { nodes?: ViewNodePos[]; remove?: string[] },
      summary: string,
      sent: { revision?: string; onUnchanged?: () => void } = {},
    ) => {
      const { nodes = [], remove = [] } = rows;
      if (nodes.length + remove.length === 0) return;
      const ops = [{ op: "set_view_layout" as const, view: VIEW, nodes, remove }];
      send({ ops, summary, revision, ...sent });
    },
    [send, revision],
  );
}

/** 動かし始めたノードのもとになった図と、そのときの大きさ（ノードの ID → 保存する大きさ） */
interface Grabbed extends Placed {
  sizes: ReadonlyMap<string, Pick<ViewNodePos, "w" | "h">>;
}

/** 描いているノードのもと: 表示モデルと、その設計の部品・位置・revision */
interface Placed {
  model: DiagramModel | null;
  parts?: DesignView["parts"];
  /** 手で決めた位置（保存待ちの移動を含む） */
  saved?: ReadonlyMap<string, ViewNodePos>;
  revision?: string;
}

/**
 * React Flow のノードと辺。保存した位置があればそれを使い、手で動かしたノードは記録して辺を段差の線に戻す。
 * 自動配置の再実行後も、保存した位置・経路を常に優先する。
 */
export function useDiagramFlow(
  d: DesignView | undefined,
  model: DiagramModel | null,
  layout: DiagramLayout | null,
  onToggleFold?: (group: string) => void,
) {
  const persist = usePersistLayout(d);
  const { editRoute } = useViewEdits();
  const stored = useMemo(() => (d ? savedLayout(d, VIEW) : new Map<string, ViewNodePos>()), [d]);
  // 送った移動。描き直しに保存前の位置を使うと、離した瞬間に一度元の位置へ戻ってしまうため、設計を読み直すまで
  // こちらを描く
  const [moves, setMoves] = useState<readonly SentMove[]>([]);
  const revision = d?.project.revision;
  const saved = useMemo(() => withMoves(stored, moves, revision), [stored, moves, revision]);
  // 枠やカードの位置・大きさを保存している最中か。まだ保存できていない位置を元に、次の移動や線の経路を作らせないために見る
  // （保存できなかったとき、次の編集だけが残る）。新しい設計を描くか、設計が変わらずに終わるまでの間だけ。設計を読み直せなかったときに
  // 止まったままにならないよう、送っている最中かも見る
  const applying = useApplying();
  const placing = applying && currentMoves(moves, revision).length > 0;
  // 使わなくなった移動は捨てる（取り消しで設計が前の revision に戻ったときに、また描かないように）
  useEffect(() => setMoves((m) => currentMoves(m, revision)), [revision]);
  const [nodes, setNodes, onNodesChange] = useNodesState<Node>([]);
  const [edges, setEdges, onEdgesChange] = useEdgesState<Edge>([]);
  // `nodes` のもとになった図と、その設計の部品と revision。ノードは描いたあとの effect で置き直すので、同時に替える
  // （新しい設計を受け取ってから置き直すまでの間に動かしたノードを、新しい設計のものとして送らないように）
  const parts = d?.parts;
  const [placed, setPlaced] = useState<Placed>({ model: null });
  // nodes を依存にすると、ノードを置き直すたびにコールバックが変わって描き直しが止まらなくなる
  const nodesRef = useRef(nodes);
  nodesRef.current = nodes;
  /** 位置と大きさを保存する。設計を読み直すまで送った位置を描く。設計が変わらずに終わったら（弾かれたなど）、それだけを外す */
  const place = useCallback(
    (nodes: ViewNodePos[], summary: string, on: string | undefined, sent = on) => {
      const mine: SentMove | null = on ? { revision: on, nodes } : null;
      if (mine) setMoves((m) => [...m, mine]);
      persist({ nodes }, summary, {
        revision: sent,
        onUnchanged: () => setMoves((m) => m.filter((x) => x !== mine)),
      });
    },
    [persist],
  );
  const onResized = useCallback(
    (id: string, w: number, h: number) => {
      const n = nodesRef.current.find((x) => x.id === id);
      if (!n) return;
      const pos = {
        id: viewIdOf(id),
        x: snap(n.position.x),
        y: snap(n.position.y),
        w: snap(w),
        h: snap(h),
      };
      place([pos], getT().diagram.resizeSummary(viewIdOf(id)), revision);
    },
    [place, revision],
  );
  useEffect(() => {
    if (!model || !layout) return;
    const view = savedView(d, VIEW);
    // 手で決めた端の付け所（側と位置）。カードにその位置の端子を描かせる
    const attachments = new Map<string, Attachment[]>();
    const attach = (node: string, id: string, side: ViewPortSide, offset: number) =>
      attachments.set(node, withAttachment(attachments.get(node), { id, side, offset }));
    const edges = flowEdges(model, layout, saved).map((edge) => {
      const manual = view?.edge?.[String(edge.data?.routeKey)];
      const tap = layout.taps.get(edge.id);
      // 線の端の付け所: 手で決めた側と位置があればそれ、無ければ自動配置の分かれ口、どちらも無ければ端子
      const handle = (
        which: "source" | "target",
        base: string | null | undefined,
        node: string,
      ) => {
        const side = manual?.[`${which}_side`];
        const offset = manual?.[`${which}_offset`];
        if (side) {
          const h = handleOf(base, side, offset);
          if (h && offset != null) attach(node, h, side, offset);
          return h;
        }
        const t = tap?.[which];
        if (!t) return base;
        const along = t.side === "left" || t.side === "right" ? t.y : t.x;
        const h = handleOf(base, t.side, along);
        if (h) attach(node, h, t.side, along);
        return h;
      };
      const sourceHandle = handle("source", edge.sourceHandle, edge.source);
      const targetHandle = handle("target", edge.targetHandle, edge.target);
      return {
        ...edge,
        sourceHandle,
        targetHandle,
        data: { ...edge.data, manual, revision },
      };
    });
    const named = namedEnds(edges);
    setNodes(
      flowNodes(model, layout, saved, { onResized, onToggleFold }).map((n) =>
        attachments.has(n.id) || named.has(n.id)
          ? {
              ...n,
              data: { ...n.data, attachments: attachments.get(n.id), namedEnds: named.get(n.id) },
            }
          : n,
      ),
    );
    setEdges(edges);
    setPlaced({ model, parts, saved, revision });
  }, [d, parts, revision, model, layout, saved, onResized, onToggleFold, setNodes, setEdges]);
  // 動かし始めたノードのもとになった図
  const grabbed = useRef<Grabbed>({ model: null, sizes: new Map() });
  const onNodeDragStart = useCallback(
    (_: unknown, node: Node, dragged: Node[]) => {
      const folded = new Set(placed.model?.cards.filter((c) => c.folded).map((c) => c.id));
      // 大きさは始めたときのものを送る（始めたときの revision を付けて送ることがあるので、あとで読んだ設計の大きさを混ぜない）。
      // たたんだカードは位置だけを変え、開いたときの大きさ（手で決めていなければ無し）はそのまま残す
      const sizes = new Map(
        (dragged.length > 0 ? dragged : [node]).map((n) => {
          const open = placed.saved?.get(viewIdOf(n.id));
          const size = folded.has(n.id)
            ? { w: open?.w ?? null, h: open?.h ?? null }
            : { w: n.width ? snap(n.width) : null, h: n.height ? snap(n.height) : null };
          return [n.id, size] as const;
        }),
      );
      grabbed.current = { ...placed, sizes };
    },
    [placed],
  );
  const onNodeDragStop = useCallback(
    (_: unknown, node: Node, dragged: Node[]) => {
      const list = (dragged.length > 0 ? dragged : [node]).filter((n) => n.type !== "block");
      const from = grabbed.current;
      const nodes = list.map((n) => ({
        id: viewIdOf(n.id),
        x: snap(n.position.x),
        y: snap(n.position.y),
        w: null,
        h: null,
        ...from.sizes.get(n.id),
      }));
      const summary = getT().diagram.moveSummary(nodes.map((n) => n.id).join(", "));
      // 位置は親からの相対なので、動かしている間に部品や図、動かしたノードかそれを囲む枠の位置が変わっていたら、始めたときの revision を付けて弾かせる。
      // ほかのカードの位置の保存などで設計を読み直しただけなら、表示モデル（useStableModel）も部品（TanStack Query は読み直しても
      // 中身が同じものを同じオブジェクトのまま残す）も同じまま
      const { model } = placed;
      const same =
        model !== null &&
        from.model === model &&
        from.parts === placed.parts &&
        list.every((n) => samePlace(model, n.id, from.saved, placed.saved));
      // 設計は同じまま図だけが変わった（別の枠をたたんだなど）ときは、revision の検査では弾けない。
      // 送らずに、置き直して元の位置に戻す
      if (!same && from.revision === placed.revision) {
        setMoves((m) => [...m]);
        toast.error(getT().diagram.moveUndone);
        return;
      }
      place(nodes, summary, placed.revision, same ? placed.revision : from.revision);
    },
    [place, placed],
  );
  // 保存待ちの位置を捨てる（元に戻す・やり直す前に。保存した位置だけを描くように）
  const resetMoved = useCallback(() => setMoves([]), []);
  // 自動配置: 手で動かした枠とカードの位置を消して、自動配置の位置に戻す（手で引いた線の経路は残す。端はカードに付いていく）。
  // 移動の保存が済むまでは、画面がこのボタンと全体のリセットを押せないようにする（DiagramPage）
  const autoLayout = useCallback(() => {
    persist({ remove: [...saved.keys()] }, getT().diagram.autoLayoutSummary);
  }, [persist, saved]);
  // 全体のリセット: 手で決めた位置と線の経路をすべて消す
  const resetView = useCallback(() => {
    editRoute(null, undefined, { revision });
  }, [editRoute, revision]);
  return {
    nodes,
    edges,
    placing,
    onNodesChange,
    onEdgesChange,
    onNodeDragStart,
    onNodeDragStop,
    resetMoved,
    autoLayout,
    resetView,
  };
}
