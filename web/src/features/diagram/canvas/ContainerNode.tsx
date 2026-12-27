import { type Node, type NodeProps, NodeResizer } from "@xyflow/react";
import { ChevronDown } from "lucide-react";
import { useT } from "@/i18n";
import { toneBorder, toneText, toneTint } from "@/lib/tone";
import { type DiagramContainer, viewIdOf } from "../model";

export type ContainerNodeType = Node<
  {
    container: DiagramContainer;
    onResized: (id: string, w: number, h: number) => void;
    /** 入れ子の枠をたたむ（系の枠は null） */
    onFold: ((group: string) => void) | null;
    /** 位置を保存している最中（大きさを変えさせない） */
    placing?: boolean;
  },
  "container"
>;

/** サブシステムの枠（parts/ のディレクトリ）。淡い地と色の枠、右上に名前。角を引いて大きさを変えられる */
export function ContainerNode({ id, data, width, height, selected }: NodeProps<ContainerNodeType>) {
  const c = data.container;
  const td = useT().diagram;
  return (
    <div
      className={`relative h-full w-full rounded-[13px] border ${toneBorder[c.tone]}`}
      style={{ width, height, background: toneTint(c.tone, "frame") }}
    >
      <NodeResizer
        isVisible={selected && !data.placing}
        minWidth={160}
        minHeight={90}
        lineClassName="!border-accent"
        handleClassName="!size-2 !bg-accent"
        onResizeEnd={(_, p) => data.onResized(id, p.width, p.height)}
      />
      <div
        className={`absolute top-1.5 right-3 flex items-center gap-1 font-bold text-[13px] ${toneText[c.tone]}`}
      >
        {data.onFold && (
          <button
            type="button"
            title={td.foldGroup}
            aria-label={td.foldGroup}
            className="nodrag nopan rounded p-0.5 hover:bg-panel-2"
            onClick={(e) => {
              e.stopPropagation();
              data.onFold?.(viewIdOf(id));
            }}
          >
            <ChevronDown size={13} />
          </button>
        )}
        {c.label}
      </div>
    </div>
  );
}
