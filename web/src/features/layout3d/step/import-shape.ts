import { ShapeFileError } from "../shape-file";
import type { StepResult } from "./convert";

/** 選べるファイルの拡張子 */
export const SHAPE_ACCEPT = ".step,.stp,.glb";

/** `shapes/` に置く名前: 元の名前の拡張子を `.glb` にし、使えない文字は `_` にする。何も残らなければ部品の ID */
export function shapeName(source: string, part: string): string {
  const stem = source
    .replace(/\.[^.]*$/, "")
    .replace(/[^A-Za-z0-9_.-]+/g, "_")
    .replace(/^[._]+|[._]+$/g, "");
  return `${stem || part}.glb`;
}

/** 選んだファイルを GLB にする（STEP は Web Worker で変換し、GLB はそのまま） */
export async function toGlb(file: File): Promise<ArrayBuffer> {
  const bytes = await file.arrayBuffer();
  return /\.glb$/i.test(file.name) ? bytes : convertStep(bytes);
}

function convertStep(step: ArrayBuffer): Promise<ArrayBuffer> {
  const worker = new Worker(new URL("./step.worker.ts", import.meta.url), { type: "module" });
  return new Promise<ArrayBuffer>((resolve, reject) => {
    worker.onmessage = ({ data }: MessageEvent<StepResult>) => {
      if ("glb" in data) resolve(data.glb.buffer);
      else reject(new ShapeFileError(data.failure));
    };
    // 変換器そのものを読み込めないときと、Worker の中の思わぬエラー
    worker.onerror = () => reject(new ShapeFileError("converter"));
    worker.postMessage(step, [step]);
  }).finally(() => worker.terminate());
}
