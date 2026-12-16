import { EventEmitter } from "node:events";
import { afterEach, expect, it, vi } from "vitest";
import { startGui } from "./project.ts";

const { child } = vi.hoisted(() => ({ child: { process: undefined as unknown } }));
vi.mock("node:child_process", () => ({ spawn: () => child.process }));
vi.mock("node:net", () => ({
  default: {
    createServer: () => ({
      once() {},
      listen(_port: number, _host: string, ready: () => void) {
        ready();
      },
      address: () => ({ port: 12345 }),
      close: (closed: () => void) => closed(),
    }),
  },
}));

function mockChild() {
  const process = Object.assign(new EventEmitter(), { exitCode: null, signalCode: null });
  child.process = process;
  return process;
}

afterEach(() => vi.unstubAllGlobals());

it("fune が存在しなければ起動をエラーとして返す", async () => {
  const process = mockChild();
  const error = Object.assign(new Error("spawn fune ENOENT"), { code: "ENOENT" });
  const fetch = vi.fn(async () => {
    if (!process.listenerCount("error")) return new Response(null, { status: 204 });
    process.emit("error", error);
    return new Promise<Response>(() => {});
  });
  vi.stubGlobal("fetch", fetch);
  await expect(startGui("missing-fune", ".")).rejects.toThrow("ENOENT");
});

it("GUI の起動確認の HTTP 要求に期限を渡す", async () => {
  mockChild();
  const fetch = vi.fn(
    async (_url: string, _init: RequestInit) => new Response(null, { status: 204 }),
  );
  vi.stubGlobal("fetch", fetch);
  const signal = new AbortController().signal;
  const timeout = vi.spyOn(AbortSignal, "timeout").mockReturnValue(signal);
  await startGui("fune", ".");
  expect(timeout).toHaveBeenCalledWith(2000);
  expect(fetch.mock.calls[0]?.[1].signal).toBe(signal);
  timeout.mockRestore();
});
