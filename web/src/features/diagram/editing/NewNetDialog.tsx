import { useCallback, useState } from "react";
import { quantityOf } from "@/api/op-values";
import { useApplying } from "@/api/ops";
import type { DesignView, NetKind, Op, QuantityView } from "@/api/types";
import { useT } from "@/i18n";
import { Field } from "@/kit/forms/Field";
import { NativeSelect } from "@/kit/forms/NativeSelect";
import { TextInput } from "@/kit/forms/TextInput";

import { OpDialog } from "@/ops/OpDialog";
import { useOpCheck } from "@/ops/use-op-check";
import { QuantityInput } from "@/quantity/QuantityInput";

type DiagramView = "power" | "signal";

type End = { part: string; port: string };

/** 未接続のポートどうしを繋いだとき: 新しいネットを作り（CreateNet）、両方のポートをそこに入れる（SetPort） */
export function NewNetDialog({
  view,
  design,
  revision,
  a,
  b,
  open,
  onOpenChange,
}: {
  /** 今の図（電源の図ならネットの種類の初期値を電源にする） */
  view: DiagramView;
  /** いまの設計（開いている間に変わっていないかを見る） */
  design: DesignView | undefined;
  /** 2 つのポートを選んだときの設計の revision */
  revision: string | undefined;
  /** 繋いだ 2 つのポート */
  a: End;
  b: End;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const t = useT();
  const tn = t.diagram.newNet;
  const [id, setId] = useState(view === "power" ? `P_${a.part}` : `BUS_${a.part}`);
  const [kind, setKind] = useState<NetKind>(view === "power" ? "power" : "data");
  const [source, setSource] = useState(`${a.part}.${a.port}`);
  const [rail, setRail] = useState<{ text: string; ok: boolean; q: QuantityView | null }>({
    text: "",
    ok: false,
    q: null,
  });
  const [protocol, setProtocol] = useState("");
  const onRail = useCallback(
    (text: string, ok: boolean, q: QuantityView | null) => setRail({ text, ok, q }),
    [],
  );

  const ends = [`${a.part}.${a.port}`, `${b.part}.${b.port}`];
  // 選んだあとに設計が変わったら、繋ぎ直してもらう（端子がほかのネットに入ったり、同じ ID の別の部品に替わったりして
  // いることがある）
  const changed = design?.project.revision !== revision;
  // 自分の確定で設計が進んでから閉じるまでの間は、知らせない
  const applying = useApplying();
  const railOk = kind !== "power" || rail.text.trim() === "" || rail.ok;
  const ops: Op[] | null =
    id && railOk && !changed
      ? [
          {
            op: "create_net",
            net: {
              id,
              kind,
              label: null,
              source: kind === "power" ? source : null,
              rail: kind === "power" && rail.q ? quantityOf(rail.q) : null,
              protocol: kind !== "power" && protocol ? protocol : null,
            },
          },
          { op: "set_port", part: a.part, port: a.port, net: id },
          { op: "set_port", part: b.part, port: b.port, net: id },
        ]
      : null;
  // ID の規則と重複はサーバー（dry_run）が検査する
  const failed = useOpCheck(ops, revision).failed;
  return (
    <OpDialog
      open={open}
      onOpenChange={onOpenChange}
      title={tn.title}
      description={tn.description(ends[0] ?? "", ends[1] ?? "")}
      ops={ops}
      revision={revision}
      summary={tn.summary(id)}
      confirmLabel={tn.confirm}
    >
      {changed && !applying && <p className="text-neg-ink text-xs">{tn.changed}</p>}
      <div className="grid grid-cols-2 gap-3">
        <Field label={tn.id} htmlFor="net-id">
          <TextInput
            id="net-id"
            mono
            value={id}
            invalid={failed}
            onChange={(e) => setId(e.target.value)}
          />
        </Field>
        <Field label={tn.kind} htmlFor="net-kind">
          <NativeSelect
            id="net-kind"
            value={kind}
            onChange={(e) => setKind(e.target.value as NetKind)}
            options={[
              { value: "power", label: tn.power },
              { value: "data", label: tn.data },
              { value: "rf", label: tn.rf },
            ]}
          />
        </Field>
      </div>
      {kind === "power" ? (
        <div className="grid grid-cols-2 gap-3">
          <Field label={tn.source} htmlFor="net-source">
            <NativeSelect
              id="net-source"
              value={source}
              onChange={(e) => setSource(e.target.value)}
              options={ends.map((e) => ({ value: e, label: e }))}
            />
          </Field>
          <Field label={tn.rail}>
            <QuantityInput
              initial=""
              dimension="Voltage"
              label={tn.railLabel}
              onChangeValid={onRail}
            />
          </Field>
        </div>
      ) : (
        <Field label={tn.protocol} htmlFor="net-proto">
          <TextInput
            id="net-proto"
            value={protocol}
            placeholder="CAN"
            onChange={(e) => setProtocol(e.target.value)}
          />
        </Field>
      )}
    </OpDialog>
  );
}
