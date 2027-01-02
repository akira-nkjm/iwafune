import { ChevronDown } from "lucide-react";
import type { OrbitView } from "@/api/types";
import { localized, useT } from "@/i18n";
import { Segmented } from "@/kit/selection/Segmented";
import { Button } from "@/ui/button";
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from "@/ui/dropdown-menu";
import type { Fit } from "./fit";
import type { FrameChoice, PlaneDim } from "./rotating-model";

/** 座標系の選択肢の文字。回転座標系は、共に回る 2 天体の名前で呼ぶ */
function choiceLabel(
  view: OrbitView,
  choice: FrameChoice,
  m: ReturnType<typeof useT>["conditions"]["viewer"],
): string {
  if (choice.kind === "ground_track") return m.viewTrack;
  if (choice.kind === "heliocentric") return m.helio.view;
  if (choice.kind !== "rotating") return m.inertial.view;
  const rf = view.rotating_frames[choice.index];
  const name = (body: string | undefined) => {
    const n = rf?.bodies.find((b) => b.body === body)?.name;
    return n ? localized(n.label, n.label_en) : (body ?? "");
  };
  return m.rotating.fixed(name(rf?.primary), name(rf?.secondary));
}

const keyOf = (c: FrameChoice) => (c.kind === "rotating" ? `rotating:${c.index}` : c.kind);

/** 図の見方の選択（1 段）: 座標系（API が返すものだけ）と、平面か 3D か（地上軌跡では出さない） */
export function FrameChoices({
  view,
  choices,
  value,
  onChange,
  dim,
  onDim,
}: {
  view: OrbitView;
  choices: readonly FrameChoice[];
  value: FrameChoice | undefined;
  onChange: (choice: FrameChoice) => void;
  dim: PlaneDim;
  onDim: (dim: PlaneDim) => void;
}) {
  const m = useT().conditions.viewer;
  return (
    <>
      <Segmented
        size="sm"
        className="max-w-full flex-wrap"
        label={m.views}
        value={value ? keyOf(value) : null}
        options={choices.map((c) => ({ value: keyOf(c), label: choiceLabel(view, c, m) }))}
        onChange={(key) => {
          const next = choices.find((c) => keyOf(c) === key);
          if (next) onChange(next);
        }}
      />
      {value && value.kind !== "ground_track" && (
        <Segmented
          size="sm"
          label={m.dims}
          value={dim}
          options={[
            { value: "plane", label: m.dimPlane },
            { value: "3d", label: m.view3d },
          ]}
          onChange={onDim}
        />
      )}
    </>
  );
}

/** 図に出すものの 1 項目 */
export interface ShownItem {
  key: string;
  label: string;
  value: boolean;
  onChange: (value: boolean) => void;
}

/** 図に出すもののメニュー。続けて切り替えられるよう、選んでも閉じない */
export function ShownMenu({ items }: { items: readonly ShownItem[] }) {
  const m = useT().conditions.viewer.overlays;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="outline" size="sm">
          {m.menu}
          <ChevronDown size={13} aria-hidden />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto min-w-48">
        {items.map((item) => (
          <DropdownMenuCheckboxItem
            key={item.key}
            checked={item.value}
            onCheckedChange={item.onChange}
            onSelect={(e) => e.preventDefault()}
          >
            {item.label}
          </DropdownMenuCheckboxItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** 図の右上に置く、縮尺の合わせ方 */
export function FitChoice({ value, onChange }: { value: Fit; onChange: (fit: Fit) => void }) {
  const m = useT().conditions.viewer.fit;
  return (
    <Segmented
      size="sm"
      label={m.label}
      value={value}
      options={[
        { value: "current", label: m.current },
        { value: "all", label: m.all },
      ]}
      onChange={onChange}
    />
  );
}
