import occtimportjs from "occt-import-js";
import wasm from "occt-import-js/dist/occt-import-js.wasm?url";
import { type StepResult, stepToGlb } from "./convert";

// STEP の変換は数秒以上かかることがあるので、画面を止めないように Web Worker で行う（1 つのファイルごとに作って捨てる）
self.onmessage = async (event: MessageEvent<ArrayBuffer>) => {
  const occt = await occtimportjs({ locateFile: () => wasm });
  let result: StepResult;
  try {
    result = stepToGlb(occt, new Uint8Array(event.data));
  } catch {
    // 変換器の中の異常終了（壊れたファイルなど）
    result = { failure: "unreadable" };
  }
  self.postMessage(result);
};
