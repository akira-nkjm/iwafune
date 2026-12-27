import type { DesignView, NetView, PartRow, TreeNode } from "@/api/types";
import { fixture } from "./fixture";

/** 部品の間のネット 1 本（`部品.ポート` どうし。`protocol` があればデータ、無ければ電源） */
export type Link = readonly [a: string, b: string, protocol?: string];

/**
 * AOCS の枠の中に部品を置き、`links` のネットでつないだ設計（系統図の配置のテスト用）。`parts` は部品 → 入れ子の
 * グループ（null なら系の枠にじかに置く）。ポートは部品ごとに `links` の順に並ぶ。
 */
export function linkedDesign(
  parts: Record<string, string | null>,
  links: readonly Link[],
): DesignView {
  const base = fixture.parts.find((p) => p.id === "PCDU") as PartRow;
  const net = fixture.nets.find((n) => n.kind === "power") as NetView;
  const group = fixture.tree.find((n) => n.id === "aocs") as TreeNode;
  const leaf = fixture.tree.find((n) => n.id === "PCDU") as TreeNode;
  const system = "aocs" as const;
  const refOf = (text: string) => {
    const [part = "", port = ""] = text.split(".");
    return { part, port };
  };
  const nets = links.map(
    ([a, b, protocol]): NetView => ({
      ...net,
      id: `${a}-${b}`,
      kind: protocol ? "data" : "power",
      power_class: protocol ? null : net.power_class,
      protocol: protocol ?? null,
      ...{ hub: null, master: null, source: null },
      members: [refOf(a), refOf(b)],
    }),
  );
  const rows = Object.entries(parts).map(
    ([id, inside]): PartRow => ({
      ...base,
      id,
      system,
      parent: inside ?? system,
      catalog: null,
      ports: nets.flatMap((n) =>
        n.members
          .filter((m) => m.part === id)
          .map((m) => ({
            ...(base.ports[0] as PartRow["ports"][number]),
            id: m.port ?? "",
            net: n.id,
          })),
      ),
    }),
  );
  const groups = [...new Set(Object.values(parts).filter((g): g is string => g !== null))];
  const inside = (parent: string) => rows.filter((p) => p.parent === parent).map((p) => p.id);
  return {
    ...fixture,
    parts: rows,
    nets,
    tree: [
      { ...group, id: system, children: [...groups, ...inside(system)] },
      ...groups.map((id) => ({
        ...group,
        ...{ id, label: id, label_en: null, parent: system, children: inside(id) },
      })),
      ...rows.map((p) => ({ ...leaf, id: p.id, label: p.id, system, parent: p.parent })),
    ],
  };
}

const numbers = (n: number) => Array.from({ length: n }, (_, i) => i + 1);

/** 制御器 1 台に、グループの中の `n` 個のセンサをデータと電源の線で 1 本ずつつないだ設計 */
export const sensorsDesign = (n: number): DesignView =>
  linkedDesign(
    { AOBC: null, ...Object.fromEntries(numbers(n).map((i) => [`SS${i}`, "SS"])) },
    numbers(n).flatMap((i): Link[] => [
      [`AOBC.SS${i}`, `SS${i}.DATA`, "I2C"],
      [`AOBC.SS${i}_PWR`, `SS${i}.PWR`],
    ]),
  );

/** 制御器 1 台に、慣性センサと、グループの中のホイール 4 台をつないだ設計（グループをたたむと線がまとまる） */
export const wheelsDesign = (): DesignView =>
  linkedDesign({ AOBC: null, IMU: null, RW1: "RW", RW2: "RW", RW3: "RW", RW4: "RW" }, [
    ...numbers(4).flatMap((i): Link[] => [
      [`AOBC.RW${i}`, `RW${i}.AOBC_RW${i}`, "RS-485"],
      [`AOBC.RW${i}_PWR`, `RW${i}.AOBC_RW${i}_PWR`],
    ]),
    ["AOBC.IMU_DATA", "IMU.DATA", "RS-422"],
    ["AOBC.IMU_GPIO1", "IMU.GPIO1", "GPIO"],
    ["AOBC.IMU_GPIO2", "IMU.GPIO2", "GPIO"],
    ["AOBC.IMU_PWR", "IMU.PWR"],
  ]);
