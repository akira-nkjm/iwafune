import type { CommandText, DesignView, ManeuverText } from "@/api/types";

/** 新しいマヌーバの欄の初期値（区分と計算の段階は選択肢の先頭。値を読むのは service） */
export function emptyManeuverText(): ManeuverText {
  return { id: "", category: "insertion", method: "impulsive" };
}

/**
 * 欄を 1 つ書き換える。天体を空にすると出発・到着・出発を行うもの・スイングバイの欄が、出発日を空にするとスイングバイの欄が
 * 画面から隠れるので、隠れた値が送られて保存を拒否されないようにここで捨てる。
 */
export function editManeuverText(
  text: ManeuverText,
  key: keyof ManeuverText,
  value: string,
): ManeuverText {
  const next = { ...text, [key]: value };
  if (key === "body" && value === "") {
    return { ...next, depart: "", arrive: "", departure_by: "", flybys: [] };
  }
  if (key === "depart" && value === "") return { ...next, flybys: [] };
  return next;
}

/**
 * 欄に打った文字列 → `fune maneuver add|set` と同じ引数（`POST /ops/from_command`）。ID が空なら null。
 * 量・真偽を読むのも、空の欄を書かないのも service（ここでは文字列のまま渡す）
 */
export function maneuverCommand(text: ManeuverText, adding: boolean): CommandText | null {
  if (!text.id) return null;
  return adding ? { command: "maneuver_add", ...text } : { command: "maneuver_set", ...text };
}

/** スラスタに選べる部品（選べるかは API の `PartRow.maneuver_thruster`。検査と同じ判定） */
export function thrusterOptions(design: DesignView): { value: string; label: string }[] {
  return design.parts.filter((p) => p.maneuver_thruster).map((p) => ({ value: p.id, label: p.id }));
}
