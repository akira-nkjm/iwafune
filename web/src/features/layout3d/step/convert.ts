/// <reference path="./occt-import-js.d.ts" />
import type { Occt } from "occt-import-js";
import { MAX_TRIANGLES } from "../limits";
import { writeGlb } from "./write-glb";

/** STEP を取り込めない理由 */
export type StepFailure = "unreadable" | "empty" | "too_fine";
/** 変換の失敗。`converter` は、変換器そのものを用意できないとき */
export type StepResult = { glb: Uint8Array<ArrayBuffer> } | { failure: StepFailure | "converter" };

/** STEP の中身を GLB にする。長さの単位はファイルに書かれたものから m に直る */
export function stepToGlb(occt: Occt, step: Uint8Array): StepResult {
  const result = occt.ReadStepFile(step, { linearUnit: "meter" });
  if (!result.success) return { failure: "unreadable" };
  const meshes = result.meshes
    .filter((m) => m.index.array.length > 0)
    .map((m) => ({
      name: m.name,
      positions: m.attributes.position.array,
      indices: m.index.array,
    }));
  if (meshes.length === 0) return { failure: "empty" };
  const triangles = meshes.reduce((n, m) => n + m.indices.length / 3, 0);
  if (triangles > MAX_TRIANGLES) return { failure: "too_fine" };
  return { glb: writeGlb(meshes) };
}
