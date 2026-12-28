import "@xyflow/react/dist/style.css";
import {
  Background,
  type Connection,
  ConnectionMode,
  type Edge,
  type Node,
  type OnEdgesChange,
  type OnNodesChange,
  ReactFlow,
} from "@xyflow/react";
import { useCallback, useState } from "react";
import type { DiagramSelection } from "../DiagramInspector";
import { CardNode } from "./CardNode";
import { ContainerNode } from "./ContainerNode";
import { DiagramZoom, PAN_SPEED, ZOOM_RANGE } from "./DiagramZoom";
import { JunctionNode } from "./JunctionNode";
import { LineStore, LineStoreContext } from "./line-store";
import { RoutedEdge } from "./RoutedEdge";

const nodeTypes = {
  card: CardNode,
  container: ContainerNode,
  junction: JunctionNode,
};
const edgeTypes = { routed: RoutedEdge };
/** 線の無いポートの一覧を開いたカードの重なり順（線のラベルと取っ手より上。RoutedEdge の LABEL_Z、EdgeEditor の HANDLE_Z） */
const OPEN_Z = 5000;
const MINIMAP_KEY = "iwafune.diagram.minimap";

/** React Flow のキャンバス。選んだカード・辺を強調し、クリックを選択に変える */
export function DiagramCanvas({
  nodes,
  edges,
  selected,
  placing,
  onSelect,
  onNodesChange,
  onEdgesChange,
  onConnect,
  onEdgesDelete,
  onNodeDragStart,
  onNodeDragStop,
}: {
  nodes: Node[];
  edges: Edge[];
  selected: DiagramSelection;
  /** 位置や線の経路などを保存している最中（その間は次の移動・大きさの変更・線の編集を始めさせない） */
  placing: boolean;
  onSelect: (s: DiagramSelection) => void;
  onNodesChange: OnNodesChange<Node>;
  onEdgesChange: OnEdgesChange<Edge>;
  onConnect: (c: Connection) => void;
  onEdgesDelete: (e: Edge[]) => void;
  onNodeDragStart: (e: unknown, node: Node, nodes: Node[]) => void;
  onNodeDragStop: (e: unknown, node: Node, nodes: Node[]) => void;
}) {
  // 線の無いポートの一覧を開いているカード（1 枚だけ。ほかのカードと線の上に出す）
  const [looseOpen, setLooseOpen] = useState<string | null>(null);
  const toggleLoose = useCallback(
    (card: string) => setLooseOpen((open) => (open === card ? null : card)),
    [],
  );
  const shownNodes = nodes.map((node) => {
    // 動かせない間につかんでも、図の全体が動かないように（React Flow は動かせるノードにだけ nopan を付ける）
    const n = placing ? { ...node, className: "nopan" } : node;
    if (n.type === "container") return { ...n, data: { ...n.data, placing } };
    if (n.type !== "card") return n;
    const open = looseOpen === n.id;
    return {
      ...n,
      ...(open ? { zIndex: OPEN_Z } : {}),
      data: {
        ...n.data,
        ...(selected?.kind === "card" ? { selected: selected.id === n.id } : {}),
        looseOpen: open,
        onToggleLoose: toggleLoose,
      },
    };
  });
  const shownEdges = edges.map((e) => ({
    ...e,
    data: { ...e.data, placing, selected: selected?.kind === "edge" && selected.id === e.id },
  }));
  // 線どうしで経路を分け合う場所（交差の飛び越し。line-store.ts）
  const [lines] = useState(() => new LineStore());
  // 全体図（ミニマップ）を出すか（このブラウザに覚える）
  const [minimap, setMinimap] = useState(() => {
    try {
      return localStorage.getItem(MINIMAP_KEY) === "on";
    } catch {
      return false;
    }
  });
  const toggleMinimap = (on: boolean) => {
    setMinimap(on);
    try {
      localStorage.setItem(MINIMAP_KEY, on ? "on" : "off");
    } catch {
      /* 保存できなくても切り替えはできる（覚えないだけ） */
    }
  };
  return (
    <LineStoreContext.Provider value={lines}>
      <ReactFlow
        nodes={shownNodes}
        edges={shownEdges}
        nodeTypes={nodeTypes}
        edgeTypes={edgeTypes}
        nodesDraggable={!placing}
        onNodesChange={onNodesChange}
        onEdgesChange={onEdgesChange}
        onConnect={onConnect}
        onEdgesDelete={onEdgesDelete}
        onNodeDragStart={onNodeDragStart}
        onNodeDragStop={onNodeDragStop}
        onNodeClick={(_, n) => {
          if (n.type === "card") onSelect({ kind: "card", id: n.id });
          else if (n.type === "junction")
            onSelect({ kind: "net", id: String((n.data as { net?: string }).net ?? "") });
        }}
        onEdgeClick={(_, e) => onSelect({ kind: "edge", id: e.id })}
        onPaneClick={() => {
          setLooseOpen(null);
          onSelect(null);
        }}
        connectionMode={ConnectionMode.Loose}
        deleteKeyCode={["Delete", "Backspace"]}
        snapToGrid
        snapGrid={[10, 10]}
        fitView
        // 選んだ線を手前に出さない。React Flow 13 の既定では取っ手（EdgeEditor の HANDLE_Z）より上に来て、
        // 線の当たり判定が取っ手のドラッグを取ってしまう
        elevateEdgesOnSelect={false}
        // トラックパッドの 2 本指のスクロールは移動、ピンチは拡大・縮小。マウスのホイールは上下、Shift 付きは左右の移動
        // （React Flow）。Ctrl / ⌘ 付きのホイールは拡大・縮小（DiagramZoom の useWheelZoom。割り当ては
        // lib/wheel-input.ts）。左ドラッグ（何もない所）と中ボタンのドラッグで移動
        panOnScroll
        panOnScrollSpeed={PAN_SPEED}
        panOnDrag={[0, 1]}
        zoomActivationKeyCode={["Meta", "Control"]}
        minZoom={ZOOM_RANGE.min}
        maxZoom={ZOOM_RANGE.max}
        proOptions={{ hideAttribution: true }}
      >
        <Background gap={20} size={1} color="var(--color-tick)" />
        <DiagramZoom
          selected={selected}
          edges={edges}
          minimap={minimap}
          onMinimap={toggleMinimap}
        />
      </ReactFlow>
    </LineStoreContext.Provider>
  );
}
