import { useState } from "react";
import { useEnumOptions } from "@/api/labels";
import { useCommandOps } from "@/api/ops";
import type { JointView, PartRow } from "@/api/types";
import { useT } from "@/i18n";
import { Field } from "@/kit/forms/Field";
import { NativeSelect } from "@/kit/forms/NativeSelect";
import { TextInput } from "@/kit/forms/TextInput";
import { OpDialog } from "@/ops/OpDialog";
import { useOpCheck } from "@/ops/use-op-check";
import {
  appliesTo,
  initialJointForm,
  type JointForm,
  jointCommand,
  removeJointCommand,
  sameJointForm,
} from "./joint-form";

/**
 * 関節の追加・編集（`fune part joint`。SetJoint）。`joint` があれば今の値を入れて開き、何も直さないうちは確定できない。
 * 打った文字列はそのまま `POST /ops/from_command` の `part_joint` に送り、読むのも検査も service（欄ごとの単位は持たない）。
 * 則（選択肢は API の語彙）で使う欄が変わる: 追尾なら向ける方向、固定なら角度。軸・範囲・角速度の上限はどちらでも使う。
 */
export function JointDialog({
  part,
  joint,
  open,
  onOpenChange,
}: {
  part: PartRow;
  joint?: JointView;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const t = useT().components.joint;
  const laws = useEnumOptions("joint_law");
  const [initial] = useState(() => initialJointForm(joint));
  const [form, setForm] = useState<JointForm>(initial);
  // 追加のときの則は、選択肢の先頭（API の並び）から始める
  const law = form.law || laws[0]?.value || "";
  const current: JointForm = { ...form, law };
  const edited = joint ? !sameJointForm(current, initial) : true;
  const made = useCommandOps(edited ? jointCommand(part.id, current) : null);
  const failed = useOpCheck(made.ops).failed;
  const uses = appliesTo(law);
  const set = (patch: Partial<JointForm>) => setForm((f) => ({ ...f, ...patch }));
  return (
    <OpDialog
      open={open}
      onOpenChange={onOpenChange}
      title={joint ? t.editTitle(part.id) : t.addTitle(part.id)}
      description={t.description}
      ops={made.ops}
      summary={joint ? t.editSummary(part.id) : t.addSummary(part.id)}
      confirmLabel={joint ? t.editConfirm : t.addConfirm}
    >
      <Field label={t.axis} htmlFor="joint-axis" hint={t.axisHint}>
        <TextInput
          id="joint-axis"
          mono
          value={form.axis}
          invalid={failed || !!made.error}
          aria-describedby={made.error ? "joint-error" : undefined}
          placeholder="0 1 0"
          onChange={(e) => set({ axis: e.target.value })}
        />
      </Field>
      <Field label={t.law} htmlFor="joint-law">
        <NativeSelect
          id="joint-law"
          value={law}
          options={laws}
          onChange={(e) => set({ law: e.target.value })}
        />
      </Field>
      {/* 追尾の則と固定の則で欄の高さは同じ（則を替えてもダイアログの高さが変わらない） */}
      {uses.track && (
        <Field label={t.track} htmlFor="joint-track" hint={t.trackHint}>
          <TextInput
            id="joint-track"
            mono
            value={form.track}
            placeholder="1 0 0"
            onChange={(e) => set({ track: e.target.value })}
          />
        </Field>
      )}
      {uses.angle && (
        <Field label={t.angle} htmlFor="joint-angle" hint={t.angleHint}>
          <TextInput
            id="joint-angle"
            mono
            value={form.angle}
            placeholder="30 deg"
            onChange={(e) => set({ angle: e.target.value })}
          />
        </Field>
      )}
      <Field label={t.range} htmlFor="joint-range" hint={t.rangeHint}>
        <TextInput
          id="joint-range"
          mono
          value={form.range}
          placeholder="-180 .. 180 deg"
          onChange={(e) => set({ range: e.target.value })}
        />
      </Field>
      <Field label={t.maxRate} htmlFor="joint-max-rate" hint={t.maxRateHint}>
        <TextInput
          id="joint-max-rate"
          mono
          value={form.maxRate}
          placeholder="1 deg/s"
          onChange={(e) => set({ maxRate: e.target.value })}
        />
      </Field>
      {/* 読み方の誤り（service が返す）の席。出ても出なくても高さは同じ */}
      <p id="joint-error" role="status" className="min-h-4 text-[11px] text-neg-ink">
        {made.error}
      </p>
    </OpDialog>
  );
}

/** 関節を外す（`fune part joint --rm`）。確認のダイアログで、同じ操作の CLI を見せる */
export function RemoveJointDialog({
  part,
  open,
  onOpenChange,
}: {
  part: PartRow;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const t = useT().components.joint;
  const made = useCommandOps(removeJointCommand(part.id));
  return (
    <OpDialog
      open={open}
      onOpenChange={onOpenChange}
      title={t.removeTitle(part.id)}
      description={t.removeDescription}
      ops={made.ops}
      summary={t.removeSummary(part.id)}
      confirmLabel={t.removeConfirm}
      destructive
    />
  );
}
