import type { Connection, Edge } from "@xyflow/react";
import { useCallback, useState } from "react";
import { toast } from "sonner";
import { useApplyOps } from "@/api/ops";
import type { DesignView } from "@/api/types";
import { getT } from "@/i18n";
import type { RoutedEdgeType } from "../canvas/RoutedEdge";
import type { DiagramModel } from "../model";
import { connectIntent, portNetsOf } from "./connect";

export type PendingNet = {
  a: { part: string; port: string };
  b: { part: string; port: string };
  /** 2 つの端子を選んだときの設計の revision */
  revision?: string;
};

/** ハンドルどうしを繋ぐ（SetPort / 新しいネット）と、辺を消す（切り離し） */
export function useDiagramConnect(model: DiagramModel | null, design: DesignView | undefined) {
  const { mutate } = useApplyOps();
  const [pending, setPending] = useState<PendingNet | null>(null);
  const onConnect = useCallback(
    (c: Connection) => {
      if (!model) return;
      const intent = connectIntent(model, c, portNetsOf(design));
      if (intent.kind === "invalid") toast.error(intent.reason);
      else if (intent.kind === "new_net")
        setPending({ a: intent.a, b: intent.b, revision: design?.project.revision });
      else
        mutate({
          ops: [{ op: "set_port", part: intent.part, port: intent.port, net: intent.net }],
          summary: getT().diagram.connectSummary(`${intent.part}.${intent.port}`, intent.net),
          revision: design?.project.revision,
        });
    },
    [model, design, mutate],
  );
  const onEdgesDelete = useCallback(
    (removed: Edge[]) => {
      if (!model) return;
      const ops = removed.flatMap((r) => {
        const e = model.edges.find((x) => x.id === r.id);
        return e?.detach
          ? [{ op: "set_port" as const, part: e.detach.part, port: e.detach.port, net: null }]
          : [];
      });
      if (ops.length === 0) toast.message(getT().diagram.mergedDetach);
      else
        mutate({
          ops,
          summary: getT().diagram.detachSummary(ops.map((o) => `${o.part}.${o.port}`).join(", ")),
          // 消した線を描いた設計のもの。そのあと端子が別のネットに移っていれば、弾かれる
          revision: (removed[0] as RoutedEdgeType | undefined)?.data?.revision,
        });
    },
    [model, mutate],
  );
  return { onConnect, onEdgesDelete, pending, clearPending: () => setPending(null) };
}
