import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { expect, it, vi } from "vitest";
import { keys } from "./keys";
import { rereadShapeFile } from "./shapes";

it("最初の読み込みの最中に保存した形状は、その読み込みの結果を使わずに読み直す", async () => {
  const answers: ((shape: string) => void)[] = [];
  const queryFn = vi.fn(() => new Promise<string>((resolve) => answers.push(resolve)));
  const qc = new QueryClient();
  const queryKey = keys.shapeFile("a.glb");
  const stop = new QueryObserver(qc, { queryKey, queryFn }).subscribe(() => {});
  const done = rereadShapeFile(qc, "a.glb");
  await vi.waitFor(() => expect(queryFn).toHaveBeenCalledTimes(2));
  answers[1]?.("after");
  answers[0]?.("before");
  await done;
  expect(qc.getQueryData(queryKey)).toBe("after");
  stop();
});
