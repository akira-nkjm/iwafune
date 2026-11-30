import { afterEach, describe, expect, it, vi } from "vitest";
import { openGuiSession } from "./client";

afterEach(() => vi.unstubAllGlobals());

describe("GUI session API", () => {
  it("exchanges the token in a same-origin request", async () => {
    const fetcher = vi.fn((_path: string, _init: RequestInit) =>
      Promise.resolve(new Response(null, { status: 204 })),
    );
    vi.stubGlobal("fetch", fetcher);
    await openGuiSession("dev-token_123");
    const [path, options] = fetcher.mock.calls[0] ?? [];
    expect(path).toBe("/api/v1/session");
    expect(options?.method).toBe("POST");
    expect(new Headers(options?.headers).get("authorization")).toBe("Bearer dev-token_123");
  });

  it("checks the cookie and reports a missing session", async () => {
    const fetcher = vi.fn((_path: string, _init: RequestInit) =>
      Promise.resolve(new Response(null, { status: 401 })),
    );
    vi.stubGlobal("fetch", fetcher);
    await expect(openGuiSession(null)).rejects.toMatchObject({ status: 401 });
    const [path, options] = fetcher.mock.calls[0] ?? [];
    expect(path).toBe("/api/v1/session");
    expect(options?.method).toBe("GET");
    expect(new Headers(options?.headers).has("authorization")).toBe(false);
  });
});
