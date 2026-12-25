import { useQueryClient } from "@tanstack/react-query";
import { type Edge, type Node, useEdgesState, useNodesState } from "@xyflow/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { keys } from "@/api/keys";
import type { DesignView, System, ViewNodePos, ViewPortSide } from "@/api/types";
import { getT, useLang } from "@/i18n";
import { type PendingPos, savedLayout, savedView, snap, unsettled } from "../editing/saved";
import { useViewEdits, VIEW, type ViewEdit } from "../editing/view-edits";
import type { DiagramLayout } from "../layout/geometry";
import { drawLayout, type LayoutPlan } from "../layout/layout";
import { SupersededError } from "../layout/plan-service";
import { diagramPlans } from "../layout/plans";
import { buildModel, type DiagramModel, viewIdOf } from "../model";
import { LAYERS, type Layer } from "../power";
import { withAttachment } from "./attachments";
import type { Attachment } from "./CardNode";
import { flowEdges, flowNodes } from "./flow";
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
  const last = useRef<{ model: DiagramModel; layout: DiagramLayout } | null>(null);
  if (model && layout && (last.current?.model !== model || last.current.layout !== layout)) {
    last.current = { model, layout };
  }
  const fresh = model !== null && layout !== null;
  const shown = fresh ? { model, layout } : last.current;
  // 失敗は、いまの入力についてのものだけ出す（別の入力に替わったら、新しい計算の結果を待つ）
  const error = failed && failed.full === full ? { message: failed.message } : null;
  return {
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
 * `rows` は読んである設計の位置から、書く位置と、消す位置（自動配置の位置に戻る）を作る。その設計の revision を
 * 付けて送るので、作ってから送るまでに設計が変わっていれば弾かれる
 */
export function usePersistLayout() {
  const qc = useQueryClient();
  const { send } = useViewEdits();
  return useCallback(
    (
      rows: (stored: ReadonlyMap<string, ViewNodePos>) => {
        nodes?: ViewNodePos[];
        remove?: string[];
      },
      summary: string,
      on: Pick<ViewEdit, "onDone" | "onError"> = {},
    ) => {
      const design = qc.getQueryData<DesignView>(keys.design);
      const { nodes = [], remove = [] } = rows(design ? savedLayout(design, VIEW) : new Map());
      if (nodes.length + remove.length === 0) return;
      send({
        ops: [{ op: "set_view_layout", view: VIEW, nodes, remove }],
        summary,
        revision: design?.project.revision,
        ...on,
      });
    },
    [qc, send],
  );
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
  const qc = useQueryClient();
  const persist = usePersistLayout();
  const [moved, setMoved] = useState<ReadonlySet<string>>(new Set());
  const stored = useMemo(() => (d ? savedLayout(d, VIEW) : new Map<string, ViewNodePos>()), [d]);
  // 保存待ちの位置（動かして離したが、読み直した設計にまだ入っていないもの）。入るまでこちらを描く。
  // 描き直しに保存前の位置を使うと、離した瞬間に一度元の位置へ戻ってしまうため
  const [pending, setPending] = useState<ReadonlyMap<string, PendingPos>>(new Map());
  const saved = useMemo(
    () => new Map([...stored, ...[...pending].map(([id, p]) => [id, p.pos] as const)]),
    [stored, pending],
  );
  // 読み直した設計に入ったら、保存待ちから外す
  useEffect(() => {
    const left = unsettled(pending, stored, d);
    if (left.size !== pending.size) setPending(left);
  }, [stored, pending, d]);
  const [nodes, setNodes, onNodesChange] = useNodesState<Node>([]);
  const [edges, setEdges, onEdgesChange] = useEdgesState<Edge>([]);
  // nodes を依存にすると、ノードを置き直すたびにコールバックが変わって描き直しが止まらなくなる
  const nodesRef = useRef(nodes);
  nodesRef.current = nodes;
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
      persist(() => ({ nodes: [pos] }), getT().diagram.resizeSummary(viewIdOf(id)));
    },
    [persist],
  );
  useEffect(() => {
    if (!model || !layout) return;
    const view = savedView(d, VIEW);
    // 手で決めた端の付け所（側と位置）。カードにその位置の端子を描かせる
    const attachments = new Map<string, Attachment[]>();
    const attach = (node: string, id: string, side: ViewPortSide, offset: number) =>
      attachments.set(node, withAttachment(attachments.get(node), { id, side, offset }));
    const edges = flowEdges(model, layout, moved, saved).map((edge) => {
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
        data: { ...edge.data, manual, revision: d?.project.revision },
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
  }, [d, model, layout, saved, moved, onResized, onToggleFold, setNodes, setEdges]);
  const onNodeDragStop = useCallback(
    (_: unknown, node: Node, dragged: Node[]) => {
      const list = (dragged.length > 0 ? dragged : [node]).filter((n) => n.type !== "block");
      setMoved((m) => new Set([...m, ...list.map((n) => n.id)]));
      const folded = new Set(model?.cards.filter((c) => c.folded).map((c) => c.id));
      // たたんだカードは位置だけを変え、開いたときの大きさ（手で決めていなければ無し）はそのまま残す。大きさは、
      // 読み直した設計のものを書く（画面の設計は、読み直した直後は 1 つ前のことがある）
      const rows = (latest: ReadonlyMap<string, ViewNodePos>) =>
        list.map((n) => {
          const id = viewIdOf(n.id);
          const open = folded.has(n.id) ? latest.get(id) : null;
          return {
            id,
            x: snap(n.position.x),
            y: snap(n.position.y),
            w: folded.has(n.id) ? (open?.w ?? null) : n.width ? snap(n.width) : null,
            h: folded.has(n.id) ? (open?.h ?? null) : n.height ? snap(n.height) : null,
          };
        });
      const pos = rows(stored);
      setPending((p) => new Map([...p, ...pos.map((x) => [x.id, { pos: x }] as const)]));
      // この移動の保存待ちだけを変える（そのあとにもう一度動かしていれば、そちらはそのまま）
      const settle = (next: (p: PendingPos) => PendingPos | null) =>
        setPending(
          (p) =>
            new Map(
              [...p].flatMap(([id, x]) => {
                const now = pos.includes(x.pos) ? next(x) : x;
                return now ? [[id, now] as const] : [];
              }),
            ),
        );
      const summary = getT().diagram.moveSummary(list.map((n) => viewIdOf(n.id)).join(", "));
      persist((latest) => ({ nodes: rows(latest) }), summary, {
        // 読み直した設計を描く（ほかの編集者がさらに動かしていれば、そちらの位置になる）。読み直せていなければ、
        // 次に読み直すまで残す
        onDone: (read) => {
          const unread = read ? undefined : qc.getQueryData<DesignView>(keys.design);
          settle((x) => (unread ? { ...x, unread } : null));
        },
        // 保存できなかったら、保存待ちの位置を取り消して元の位置に戻す
        onError: () => settle(() => null),
      });
    },
    [persist, model, stored, qc],
  );
  // 手で動かした印と保存待ちの位置を捨てる（配置を戻す・元に戻す・やり直す前に。保存した位置だけを描くように）
  const resetMoved = useCallback(() => {
    setMoved(new Set());
    setPending(new Map());
  }, []);
  // 自動配置: 手で動かした枠とカードの位置を消して、自動配置の位置に戻す（手で引いた線の経路は残す。端はカードに付いていく）
  const autoLayout = useCallback(() => {
    setMoved(new Set());
    setPending(new Map());
    // 保存待ちの移動も消す。まだ保存の途中なら版ずれとして弾かれ、読み直した図とその知らせが出る
    persist(
      (latest) => ({ remove: [...new Set([...latest.keys(), ...pending.keys()])] }),
      getT().diagram.autoLayoutSummary,
    );
  }, [persist, pending]);
  return { nodes, edges, onNodesChange, onEdgesChange, onNodeDragStop, resetMoved, autoLayout };
}
