import { QueryClient, QueryObserver, type UseQueryOptions } from "@tanstack/react-query";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { markTyped, resetTypingClock } from "@/lib/typing-clock";
import { ApiError, api } from "./client";
import { keys } from "./keys";
import { useCommandOps, useEclipseCaseOp, useGeometryCaseOps, useTextOp } from "./ops";
import type { CommandText, Op, SetText } from "./types";

let client: QueryClient;
let observer: QueryObserver<unknown, ApiError> | undefined;
let unsubscribe: (() => void) | undefined;
let debounced: string | undefined;
let cleanup: (() => void) | undefined;

// DOM なしで描き直しと effect の後始末を行い、入力待ちと問い合わせは実装どおりに動かす。
vi.mock("react", async (original) => ({
  ...(await original<typeof import("react")>()),
  useRef: (current: string) => ({ current }),
  useState: (initial: string) => {
    debounced ??= initial;
    return [
      debounced,
      (next: string) => {
        debounced = next;
      },
    ];
  },
  useEffect: (effect: () => () => void) => {
    cleanup?.();
    cleanup = effect();
  },
}));

vi.mock("@tanstack/react-query", async (original) => ({
  ...(await original<typeof import("@tanstack/react-query")>()),
  useQueryClient: () => client,
  useQuery: (options: UseQueryOptions<unknown, ApiError>) => {
    if (!observer) {
      observer = new QueryObserver(client, options);
      unsubscribe = observer.subscribe(() => {});
    } else {
      observer.setOptions(options);
    }
    return observer.getCurrentResult();
  },
}));

vi.mock("./client", async (original) => ({
  ...(await original<typeof import("./client")>()),
  api: vi.fn(),
}));

const op: Op = { op: "remove_part", id: "A" };
const command: CommandText = { command: "mode_duration", mode: "A", duration: "1 s" };
const text: SetText = {
  item: null,
  path: "A.mass",
  value: "1 kg",
  source: null,
  at: null,
  note: null,
  min: null,
  max: null,
  ops: [],
};

beforeEach(() => {
  vi.useFakeTimers();
  resetTypingClock();
  client = new QueryClient();
  client.setQueryData(keys.project, { revision: "r1" });
  vi.mocked(api).mockReset();
});

afterEach(() => {
  cleanup?.();
  cleanup = undefined;
  debounced = undefined;
  unsubscribe?.();
  observer = undefined;
  client.clear();
  vi.useRealTimers();
  resetTypingClock();
});

describe("Op の組み立ての問い合わせ", () => {
  it.each([
    {
      delay: 250,
      endpoint: "/ops/from_command",
      render: (typed: boolean) => useCommandOps(typed ? command : null),
    },
    {
      delay: 250,
      endpoint: "/ops/from_text",
      render: (typed: boolean) => useTextOp(typed ? text : null),
    },
    {
      delay: 500,
      endpoint: "/ops/case_from_eclipse",
      render: (typed: boolean) => useEclipseCaseOp("A", typed ? "2026-12-04" : null, ""),
    },
    {
      delay: 400,
      endpoint: "/ops/cases_from_geometry",
      render: (typed: boolean) =>
        useGeometryCaseOps(typed ? { phase: null, prefix: "A", mode: null } : null),
    },
  ])("$endpoint は最後の打鍵から $delay ms 待つ", async ({ delay, endpoint, render }) => {
    vi.mocked(api).mockResolvedValue(op);
    render(false);
    markTyped();
    render(true);
    await vi.advanceTimersByTimeAsync(delay - 1);
    render(true);
    expect(api).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    render(true);
    expect(api).toHaveBeenCalledExactlyOnceWith(
      endpoint,
      expect.objectContaining({
        body: expect.any(Object),
      }),
    );
  });

  it("入力が変わったとき、コマンドだけが前の結果を下書き用に返す", async () => {
    vi.mocked(api)
      .mockResolvedValueOnce([op])
      .mockImplementation(() => new Promise(() => {}));
    useCommandOps(command);
    await vi.advanceTimersByTimeAsync(0);
    expect(useCommandOps(command)).toEqual({ ops: [op], latest: [op], error: null });

    const next = { ...command, duration: "2 s" };
    markTyped();
    expect(useCommandOps(next)).toEqual({ ops: null, latest: [op], error: null });
    await vi.advanceTimersByTimeAsync(250);
    expect(useCommandOps(next)).toEqual({ ops: null, latest: [op], error: null });
    expect(observer?.getCurrentResult().isPlaceholderData).toBe(true);
    expect(useCommandOps(null)).toEqual({ ops: null, latest: null, error: null });
  });

  it("値の入力は前の結果を残さず、サーバーのエラー文を返す", async () => {
    vi.mocked(api)
      .mockResolvedValueOnce(op)
      .mockRejectedValueOnce(new ApiError(400, "invalid_value", "Invalid value"));
    useTextOp(text);
    await vi.advanceTimersByTimeAsync(0);
    expect(useTextOp(text)).toEqual({ op, error: null });

    const next = { ...text, value: "bad" };
    useTextOp(next);
    expect(useTextOp(next)).toEqual({ op: null, error: null });
    await vi.advanceTimersByTimeAsync(0);
    expect(useTextOp(next)).toEqual({ op: null, error: "Invalid value" });
    expect(api).toHaveBeenCalledTimes(2);
  });
});
