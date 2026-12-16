import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError, api } from "./client";

afterEach(() => vi.unstubAllGlobals());

describe("api", () => {
  it("本文の読み取りに失敗しても ApiError にする", async () => {
    const body = new ReadableStream({
      start(c) {
        c.error(new Error("connection reset"));
      },
    });
    vi.stubGlobal("fetch", () => Promise.resolve(new Response(body, { status: 200 })));
    const err = await api("/x").catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiError);
    expect(err).toMatchObject({ status: 0, code: "network" });
  });
});
