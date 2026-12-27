import {
  EdgeLabelRenderer,
  Handle,
  Position,
  useConnection,
  useInternalNode,
  useUpdateNodeInternals,
} from "@xyflow/react";
import { useEffect, useRef } from "react";
import { useT } from "@/i18n";
import { cn } from "@/lib/cn";
import type { Side, Size } from "../layout/geometry";
import { type DiagramCard, ownerOf } from "../model";
import { type PortDot, SIDE_POSITION } from "./port-dots";

/** 一覧の 1 列に並べるポートの数（多いときは列を増やす） */
const ROWS = 12;
/** 落とす先のポートの名前の重なり順（線のラベルより上。RoutedEdge の LABEL_Z） */
const NAME_Z = 3500;

/** 点の名前を置く向き（カードの外側） */
const NAME_AT: Record<Side, string> = {
  left: "translate(calc(-100% - 8px), -50%)",
  right: "translate(8px, -50%)",
  top: "translate(-50%, calc(-100% - 8px))",
  bottom: "translate(-50%, 8px)",
};

/**
 * ふだんは点を描かないポート。まとめた線に入っているもの（`bundled`）と、線の無いもの（`loose`）。
 * - ほかのカードのポートからつなぐドラッグの間だけ、点を出して落とせるようにする（近づいた点の名前も出す）。
 * - 線の無いものは、カードの隅に「+N」の印を出す。押すと名前の一覧が開き、行からドラッグしてつなぎ始められる
 *   （行へ落としてもよい）。
 * どれも配置と線は変えない。
 */
export function HiddenPorts({
  id,
  card,
  size,
  connectable,
  bundled,
  loose,
  open,
  onToggle,
}: {
  id: string;
  card: DiagramCard;
  size: Size;
  connectable: boolean;
  bundled: readonly PortDot[];
  loose: readonly PortDot[];
  open: boolean;
  onToggle: () => void;
}) {
  const t = useT().diagram;
  // ほかのカードからのドラッグ中か
  const connecting = useConnection((c) => connectable && c.inProgress && c.fromNode.id !== id);
  const over = useConnection((c) =>
    c.inProgress && c.toHandle?.nodeId === id ? (c.toHandle.id ?? null) : null,
  );
  // 一覧を開いている間は、線の無いポートのハンドルは一覧の行（同じ ID のハンドルを 2 つ作らない）
  const dots = connecting ? [...bundled, ...(open ? [] : loose)] : [];
  // 増えた・消えたハンドルの位置を React Flow に測り直させる（近くで離しても吸い付くように）
  const shown = [open, ...dots.map((d) => d.id), ...(open ? loose.map((d) => d.id) : [])].join();
  const updateNodeInternals = useUpdateNodeInternals();
  // 初めて描いたときは測り直さない。React Flow が全カードを測る前に 1 枚だけ測ることになり、最初の全体表示が
  // そのカードだけに寄ってしまう
  const measured = useRef(shown);
  useEffect(() => {
    if (measured.current === shown) return;
    measured.current = shown;
    updateNodeInternals(id);
  }, [shown, id, updateNodeInternals]);
  const title = (port: string) => `${ownerOf(card) ?? card.members.join(", ")}.${port}`;
  const target = dots.find((d) => d.id === over);
  return (
    <>
      {dots.map((dot) => (
        <Handle
          key={dot.id}
          id={dot.id}
          type="source"
          position={SIDE_POSITION[dot.side]}
          isConnectableStart={false}
          className="!size-1.5 !min-h-0 !min-w-0 !border-0 !bg-accent"
          style={{ left: dot.x, top: dot.y, transform: "translate(-50%, -50%)" }}
          title={title(dot.port)}
        />
      ))}
      {target && <DotName id={id} dot={target} />}
      {loose.length > 0 && (
        <button
          type="button"
          aria-expanded={open}
          aria-label={t.loosePorts(loose.length)}
          title={`${t.loosePorts(loose.length)}: ${loose.map((p) => p.port).join(", ")}`}
          className={cn(
            "nodrag nopan absolute right-1 rounded px-1 font-mono text-[9px] text-ink-3 leading-[1.4] hover:bg-panel hover:text-ink",
            card.assembly ? "top-1" : "bottom-0.5",
          )}
          onClick={(e) => {
            e.stopPropagation();
            onToggle();
          }}
        >
          +{loose.length}
        </button>
      )}
      {open && loose.length > 0 && (
        // biome-ignore lint/a11y/noStaticElementInteractions: 一覧の上のクリックでカードを選ばないようにするだけ
        // biome-ignore lint/a11y/useKeyWithClickEvents: 同上
        <div
          data-testid="loose-ports"
          className="nodrag nopan absolute left-0 grid w-max cursor-default gap-x-1 rounded-md border border-line bg-panel p-1 text-left shadow-lg"
          style={{
            top: size.height + 6,
            gridAutoFlow: "column",
            gridTemplateRows: `repeat(${Math.min(ROWS, loose.length)}, auto)`,
          }}
          onClick={(e) => e.stopPropagation()}
        >
          {loose.map((p) => (
            <Handle
              key={p.id}
              id={p.id}
              type="source"
              position={Position.Right}
              isConnectable={connectable}
              title={title(p.port)}
              className="!static !h-auto !w-auto !min-w-0 !transform-none !rounded !border-0 !bg-transparent hover:!bg-panel-2"
            >
              <span className="pointer-events-none flex items-center gap-1 whitespace-nowrap px-1 py-0.5 font-mono text-[10px] text-ink leading-tight">
                <span className="size-1.5 shrink-0 rounded-full bg-ink-3" />
                {p.port}
              </span>
            </Handle>
          ))}
        </div>
      )}
    </>
  );
}

/** ドラッグの先が近づいた点の、ポートの名前（線とラベルの上に描く） */
function DotName({ id, dot }: { id: string; dot: PortDot }) {
  const at = useInternalNode(id)?.internals.positionAbsolute;
  if (!at) return null;
  return (
    <EdgeLabelRenderer>
      <div
        className="pointer-events-none absolute whitespace-nowrap rounded-[4px] bg-accent px-1 font-mono text-[10px] text-panel leading-tight"
        style={{
          transform: `translate(${at.x + dot.x}px, ${at.y + dot.y}px) ${NAME_AT[dot.side]}`,
          zIndex: NAME_Z,
        }}
      >
        {dot.port}
      </div>
    </EdgeLabelRenderer>
  );
}
