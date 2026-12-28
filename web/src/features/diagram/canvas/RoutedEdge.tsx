import {
  BaseEdge,
  type Edge,
  EdgeLabelRenderer,
  type EdgeProps,
  type Position,
  useReactFlow,
} from "@xyflow/react";
import { useContext, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import type { ViewEdge, ViewPortSide } from "@/api/types";
import { getT } from "@/i18n";
import { uiVar } from "@/lib/tone";
import { EdgeEditor } from "../editing/EdgeEditor";
import { RouteControls } from "../editing/RouteControls";
import { finished, type Sent } from "../editing/saved";
import { useViewEdits } from "../editing/view-edits";
import type { Box, Pt } from "../layout/geometry";
import { TITLE_H } from "../layout/geometry";
import { endNamesBox, labelBox, overlaps, placeLabels } from "../layout/labels";
import { followEnds, orthogonal, storedRoute } from "../layout/routes";
import { type DiagramEdge, endNames } from "../model";
import { jumpPath, labelPoint } from "./jumps";
import { LineStoreContext, useDrawnLabel, useOtherLines } from "./line-store";

export type RoutedEdgeType = Edge<
  {
    routeKey: string;
    /** 線のネット（同じネットの線どうしは交差に飛び越しを入れない） */
    nets: string[];
    /** 消したときに切り離すポート（まとめたカードでは null） */
    detach: DiagramEdge["detach"];
    manual?: ViewEdge;
    /** `manual` を読んだ設計の revision */
    revision?: string;
    points: Pt[] | null;
    color: string;
    dashed: boolean;
    label: string | null;
    sourceLabel: string | null;
    targetLabel: string | null;
    selected: boolean;
    /** カードや枠の位置を保存している最中 */
    placing?: boolean;
    labelAt?: Pt;
  },
  "routed"
>;

type Props = EdgeProps<RoutedEdgeType>;

/** 自動配置の経路の端と、画面上の端子の位置のずれの許容 [px] */
const END_TOLERANCE = 2;

/** 線のラベルの重なり順（React Flow のノードより上） */
const LABEL_Z = 1000;

/** 線の端の向き（React Flow の Position は left / right / top / bottom の文字列） */
const sideOf = (p: Position): ViewPortSide => p;

function geometry(props: Props, preview: Pt[] | null) {
  const { data, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition } = props;
  const source = { x: sourceX, y: sourceY };
  const target = { x: targetX, y: targetY };
  const manual = data?.manual?.points.map(([x, y]) => ({ x, y }));
  // 自動配置の経路の両端が、画面上の端子の位置と合っているか。自動配置の座標と、DOM から測った端子の位置は
  // 小数の端数でわずかにずれるので、完全一致ではなく END_TOLERANCE までのずれを同じとみなす
  const near = (p: Pt | undefined, x: number, y: number) =>
    !!p && Math.abs(p.x - x) <= END_TOLERANCE && Math.abs(p.y - y) <= END_TOLERANCE;
  const fresh =
    near(data?.points?.[0], sourceX, sourceY) && near(data?.points?.at(-1), targetX, targetY);
  // 手で引いた経路は、端のカードを動かしていたら端をいまの端子につなぎ直す（followEnds）。
  // 自動配置の経路は、端が合っていればそのまま描き（端数のずれで 1 px の段ができないように）、
  // 合わなければ（カードを動かしたら）段差の線に戻す
  const points =
    preview ??
    (manual
      ? followEnds(
          manual,
          { at: source, side: sideOf(sourcePosition) },
          { at: target, side: sideOf(targetPosition) },
        )
      : fresh && data?.points
        ? data.points
        : orthogonal([
            source,
            ...(data?.points?.slice(1, -1) ?? [
              { x: (sourceX + targetX) / 2, y: sourceY },
              { x: (sourceX + targetX) / 2, y: targetY },
            ]),
            target,
          ]));
  return { points, fresh };
}

const samePoints = (a: readonly Pt[], b: readonly Pt[]) =>
  a.length === b.length && a.every((p, i) => p.x === b[i]?.x && p.y === b[i]?.y);

const NO_NETS: string[] = [];

/** この線の端に書く端子の名前の箱（まとめた線は縦に並んだ名前の全体）。経路の向きではなく、名前を描くのと同じ端子の側で決める（LineLabels） */
function nameBoxes(props: Props): Box[] {
  const { data, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition } = props;
  return (
    [
      [data?.sourceLabel, { x: sourceX, y: sourceY }, sourcePosition],
      [data?.targetLabel, { x: targetX, y: targetY }, targetPosition],
    ] as const
  ).flatMap(([label, at, side]) => (label ? [endNamesBox(at, sideOf(side), endNames(label))] : []));
}

/**
 * 線のラベルの位置。自動配置の位置が空いていればそこ、ほかのカードを動かして名前やカードが重なったら、ほかの線の
 * ラベルも避けて置き直す。決めた位置は、ほかの線が避けられるように登録する。
 * 置ける場所が無ければ null（自動配置と同じく、重ねずにラベルを出さない）
 */
function useLineLabel(
  props: Props,
  points: Pt[],
  names: Box[],
  fresh: boolean,
  editing: boolean,
): Pt | null {
  const { getNodes, getInternalNode } = useReactFlow();
  const store = useContext(LineStoreContext);
  const text = props.data?.label ?? "";
  // 避けるもの: カードと、枠の見出しの帯と、線の端の端子の名前（自動配置のラベルと同じ。layout.ts）。ほかの線の
  // 名前は、いま描いている場所で見る（変われば useOtherLines の購読で描き直す）
  const obstacles: Box[] = getNodes()
    .filter((n) => n.type === "card" || n.type === "container")
    .flatMap((n) => {
      const internal = getInternalNode(n.id);
      return internal
        ? [
            {
              ...internal.internals.positionAbsolute,
              width: n.measured?.width ?? 150,
              height: n.type === "container" ? TITLE_H : (n.measured?.height ?? 52),
            },
          ]
        : [];
    });
  obstacles.push(...names, ...(store?.otherNames(props.id) ?? []));
  const planned = !editing && fresh ? props.data?.labelAt : undefined;
  const auto = !!planned && !obstacles.some((b) => overlaps(labelBox(planned, text), b));
  const at = auto ? planned : replaced();
  useDrawnLabel(props.id, text && at ? { box: labelBox(at, text), auto } : null);
  return at;

  function replaced(): Pt | null {
    // ほかの線の経路も、いま描いているもので見る（カードを動かした線・手で引いた線は、自動配置の経路と違う）
    const routes = store?.routes() ?? new Map<string, Pt[]>();
    routes.set(props.id, points);
    const blocked = [...obstacles, ...(store?.otherLabels(props.id) ?? [])];
    return placeLabels(routes, new Map([[props.id, text]]), blocked).get(props.id) ?? null;
  }
}

/** 端子の名前の文字列。まとめた線は名前がいくつもあるので縦に並べる（場所は layout/ports.ts の nameMargins が空ける） */
const endText = (label: string | null | undefined) => label && endNames(label).join("\n");

/**
 * 端子の名前を置く向き。カードの外の、線の脇: 上下の側は線の右（上の側は上へ、下の側は下へ）、左右の側は線の上
 * （左の側は左へ、右の側は右へ）。端子の真上に重ねるとカードの縁や隣の端子の名前と重なるため。
 */
const END_LABEL: Record<ViewPortSide, string> = {
  top: "translate(4px, calc(-100% - 2px))",
  bottom: "translate(4px, 2px)",
  left: "translate(calc(-100% - 4px), calc(-100% - 1px))",
  right: "translate(4px, calc(-100% - 1px))",
};

function LineLabels({
  data,
  mid,
  start,
  finish,
  startSide,
  finishSide,
}: {
  data: Props["data"];
  mid: Pt | null;
  start: Pt;
  finish: Pt;
  startSide: ViewPortSide;
  finishSide: ViewPortSide;
}) {
  const labels = [
    { key: "protocol", label: data?.label, at: mid, shift: "translate(-50%, -50%)", main: true },
    {
      key: "source",
      label: endText(data?.sourceLabel),
      at: start,
      shift: END_LABEL[startSide],
      main: false,
    },
    {
      key: "target",
      label: endText(data?.targetLabel),
      at: finish,
      shift: END_LABEL[finishSide],
      main: false,
    },
  ];
  return (
    <>
      {labels.map(
        ({ key, label, at, shift, main }) =>
          label &&
          at && (
            <div
              key={key}
              className={
                main
                  ? "nodrag nopan pointer-events-none absolute rounded-[5px] bg-panel/95 px-1 font-bold text-[10px] text-ink"
                  : "pointer-events-none absolute whitespace-pre rounded-[4px] bg-panel/90 px-0.5 font-mono text-[9.5px] text-ink-3 leading-none"
              }
              style={{
                transform: `translate(${at.x}px, ${at.y}px) ${shift}`,
                textAlign: shift === END_LABEL.left ? "right" : undefined,
                // 枠（サブシステムの箱）やカードの上に描く。下に描くと枠の地に隠れて読めない
                zIndex: LABEL_Z,
              }}
            >
              {label}
            </div>
          ),
      )}
    </>
  );
}

/**
 * 系統図の線。自動配置の経路か手で引いた経路を描き、ほかのネットの線と交わる所に飛び越しを入れる（水平の線が
 * 垂直の線をまたぐ。相手の経路は line-store.ts で分け合うので、手で引いた線や動かした線にも入る）。選ぶと取っ手
 * （EdgeEditor）と操作のボタン（RouteControls: 自動に戻す・端子の側を変える）を出す。端子の側は表示だけで、
 * つながりは変えない。
 */
export function RoutedEdge(props: Props) {
  // 辺の ID はネットの中の連番なので、たたむと別の線が同じ ID になることがある。引きかけ・保存待ちの経路を別の線に
  // 引き継がないよう、線のキーで作り直す
  return <Line key={props.data?.routeKey} {...props} />;
}

/** 送った経路と、引いたときに描いていた設計の revision */
interface SentRoute extends Sent {
  points: Pt[];
  revision?: string;
}

function Line(props: Props) {
  const { data, sourceX, sourceY, targetX, targetY } = props;
  const { editRoute: edit } = useViewEdits();
  const [preview, setPreview] = useState<Pt[] | null>(null);
  const revision = data?.revision;
  // 送った経路（送った順）と、引いたときに描いていた設計の revision。離した瞬間に元の経路へ戻らないように、設計を
  // 読み直して revision が変わるまで描く（保存できた経路は新しい設計に入っている。editing/saved.ts の currentMoves と同じ）
  const [sent, setSent] = useState<readonly SentRoute[]>([]);
  useEffect(() => setSent((s) => s.filter((x) => x.revision === revision)), [revision]);
  const waiting = sent.filter((x) => x.revision === revision);
  const pending = waiting.at(-1)?.points ?? null;
  // カードの位置か線の経路（ほかの線も）を保存している間は、次の編集を始めさせない（保存できなかったとき、まだ保存していない位置を
  // 元にした経路だけが残らないように）
  const locked = !!data?.placing || waiting.some((x) => x.saving);
  const shown = preview ?? pending;
  const { points, fresh } = geometry(props, shown);
  // 取っ手を押したときの経路と revision
  const grabbed = useRef<{ points: Pt[]; revision?: string } | null>(null);
  const onPreview = (next: Pt[] | null) => {
    if (!next) grabbed.current = null;
    setPreview(next);
  };
  const onGrab = () => {
    grabbed.current = { points, revision };
  };
  const names = nameBoxes(props);
  const others = useOtherLines(props.id, points, data?.nets ?? NO_NETS, names);
  const path = jumpPath(points, others);
  const mid = useLineLabel(props, points, names, fresh, !!data?.manual || !!shown);
  const save = (pts: Pt[], sides = data?.manual, onUnchanged?: () => void) => {
    if (!data) return;
    if (locked) {
      onUnchanged?.();
      return;
    }
    // 行全体を書くので、もとにした経路の revision を付け、古くなっていれば弾かれるようにする。動かしている間に
    // 設計を読み直しても、経路が同じならいまの revision でよい
    const from = grabbed.current;
    const same = !from || samePoints(from.points, geometry(props, pending).points);
    // 設計は同じまま図だけが変わったときは、revision の検査では弾けないので送らない（use-diagram-flow.ts の移動と同じ）
    if (!same && from.revision === revision) {
      onUnchanged?.();
      toast.error(getT().diagram.moveUndone);
      return;
    }
    const route = storedRoute(pts, sides);
    const points = route.points.map(([x, y]) => ({ x, y }));
    const mine: SentRoute = { points, revision, saving: true };
    setSent((s) => [...s, mine]);
    edit(data.routeKey, route, {
      revision: same ? revision : from.revision,
      onDone: (changed) => {
        setSent((s) => finished(s, mine, changed));
        if (!changed) onUnchanged?.();
      },
    });
  };
  const start = { x: sourceX, y: sourceY };
  const finish = { x: targetX, y: targetY };
  return (
    <>
      <BaseEdge
        id={props.id}
        path={path}
        interactionWidth={14}
        style={{
          stroke: data?.color ?? uiVar.ink3,
          strokeWidth: data?.selected ? 3 : 1.6,
          strokeDasharray: data?.dashed ? "5 3" : undefined,
        }}
      />
      <EdgeLabelRenderer>
        {data?.selected && (
          <>
            <EdgeEditor
              points={points}
              locked={locked}
              onGrab={onGrab}
              onChange={(next) => save(next)}
              onPreview={onPreview}
            />
            <RouteControls
              at={mid ?? labelPoint(points)}
              manual={data.manual}
              source={props.source}
              target={props.target}
              start={start}
              finish={finish}
              points={points}
              locked={locked}
              onGrab={onGrab}
              onPreview={onPreview}
              onReset={() => edit(data.routeKey, undefined, { revision })}
              // 端を縁の好きな位置へ付け替えた: 側と位置（左か上の角からの距離）を経路と一緒に保存する
              onAttach={(end, { side, offset, points: next }, onUnchanged) =>
                save(
                  next,
                  {
                    ...storedRoute(points, data.manual),
                    [`${end}_side`]: side,
                    [`${end}_offset`]: offset,
                  },
                  onUnchanged,
                )
              }
              // 側だけを選び直した: 位置は端子の並びで決まる位置に戻す
              onSide={(end, side) =>
                save(points, {
                  ...storedRoute(points, data.manual),
                  [`${end}_side`]: side,
                  [`${end}_offset`]: undefined,
                })
              }
            />
          </>
        )}
        <LineLabels
          data={data}
          mid={mid}
          start={start}
          finish={finish}
          startSide={sideOf(props.sourcePosition)}
          finishSide={sideOf(props.targetPosition)}
        />
      </EdgeLabelRenderer>
    </>
  );
}
