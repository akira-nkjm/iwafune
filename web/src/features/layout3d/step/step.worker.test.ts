import { afterEach, expect, it, vi } from "vitest";

const load = vi.hoisted(() => vi.fn());
vi.mock("occt-import-js", () => ({ default: load }));
vi.mock("occt-import-js/dist/occt-import-js.wasm?url", () => ({ default: "occt.wasm" }));

afterEach(() => vi.unstubAllGlobals());

it.each([
  ["変換器を用意できない", () => Promise.reject(new Error("no wasm")), "converter"],
  [
    "変換器の中で異常終了した",
    async () => ({
      ReadStepFile: () => {
        throw new Error("abort");
      },
    }),
    "unreadable",
  ],
])("%sときも、待っている側に理由を返す", async (_, loaded, failure) => {
  load.mockImplementation(loaded);
  const scope = { postMessage: vi.fn(), onmessage: async (_event: { data: ArrayBuffer }) => {} };
  vi.stubGlobal("self", scope);
  vi.resetModules();
  await import("./step.worker");
  await scope.onmessage({ data: new ArrayBuffer(4) });
  expect(scope.postMessage.mock.calls).toEqual([[{ failure }, { transfer: [] }]]);
});
