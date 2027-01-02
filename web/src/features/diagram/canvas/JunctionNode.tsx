import { Handle, type Node, type NodeProps, Position } from "@xyflow/react";

export type JunctionNodeType = Node<{ net: string; color: string }, "junction">;

/**
 * 供給元もマスターも無い 3 点以上のネットの分岐点。線と同じ色の点を、線の枝分かれする所に描く。ここにポートを
 * 落とすとそのネットに参加する。
 * 線を点の中心（JUNCTION_ANCHOR）につなぐため、ハンドルは中心に置いた大きさ 0 の要素にし、つかむ範囲は疑似要素で
 * 丸の全体に広げる。React Flow はハンドルに最小の大きさを付け、右向きのハンドルを transform で半分ずらすので、
 * どちらも消す（Tailwind の translate-0 は translate を変えるだけで、transform は消えない）
 */
export function JunctionNode({ data }: NodeProps<JunctionNodeType>) {
  return (
    <div className="grid size-3 place-items-center" title={data.net}>
      <span className="size-2 rounded-full" style={{ background: data.color }} />
      <Handle
        id="j"
        type="source"
        position={Position.Right}
        className="!top-1/2 !left-1/2 !right-auto !size-0 !min-h-0 !min-w-0 !transform-none !border-0 !bg-transparent after:absolute after:-inset-1.5 after:content-['']"
      />
    </div>
  );
}
