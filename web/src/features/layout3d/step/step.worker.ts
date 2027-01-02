import occtimportjs from "occt-import-js";
import wasm from "occt-import-js/dist/occt-import-js.wasm?url";
import { type StepResult, stepToGlb } from "./convert";

// STEP の変換は数秒以上かかることがあるので、画面を止めないように Web Worker で行う（1 つのファイルごとに作って捨てる）
self.onmessage = async (event: MessageEvent<ArrayBuffer>) => {
  // この関数が失敗（reject）しても呼んだ側の `onerror` には届かないので、どの失敗も返事にする
  let result: StepResult = { failure: "converter" };
  try {
    const occt = await occtimportjs({ locateFile: () => wasm });
    // ここから先の異常終了は、変換器の中で起きたもの（壊れたファイルなど）
    result = { failure: "unreadable" };
    result = stepToGlb(occt, new Uint8Array(event.data));
  } catch {
    // `result` に、どこまで進んだかに合う理由が入っている
  }
  // GLB は写さずに渡す（大きいと数十 MB になる）
  self.postMessage(result, { transfer: "glb" in result ? [result.glb.buffer] : [] });
};
