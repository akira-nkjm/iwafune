import { Handle, type Node, type NodeProps, Position } from "@xyflow/react";

export type JunctionNodeType = Node<{ net: string }, "junction">;

/**
 * 供給元もマスターも無い 3 点以上のネットの分岐点。ここにポートを落とすとそのネットに参加する。
 * React Flow は右向きのハンドルを transform で半分ずらす。残すと線の始点が自動配置の点（JUNCTION_ANCHOR）から
 * ずれて経路が崩れるので、transform を消す（Tailwind の translate-0 は translate を変えるだけで、transform は消えない）
 */
export function JunctionNode({ data }: NodeProps<JunctionNodeType>) {
  return (
    <div className="size-3 rounded-full border-2 border-ink-3 bg-panel" title={data.net}>
      <Handle
        id="j"
        type="source"
        position={Position.Right}
        className="!inset-0 !size-3 !transform-none !border-0 !bg-transparent"
      />
    </div>
  );
}
