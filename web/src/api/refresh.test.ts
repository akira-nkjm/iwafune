import { QueryClient } from "@tanstack/react-query";
import { expect, it, vi } from "vitest";
import { afterReload, reloadWaiter } from "./refresh";

const key = ["parts"];
const client = (read: () => Promise<string>) =>
  new QueryClient({ defaultOptions: { queries: { queryFn: read, retry: false } } });

it("読み直しが終わっていれば、すぐ知らせる", async () => {
  const qc = client(async () => "old");
  await qc.fetchQuery({ queryKey: key });
  const then = vi.fn();
  afterReload(qc, key, then);
  expect(then).toHaveBeenCalledTimes(1);
});

it("読み直しに失敗したら、次に読めるまで知らせない。中身が前と同じでも、読めたら 1 回だけ知らせる", async () => {
  const read = vi.fn(async () => "old");
  const qc = client(read);
  await qc.fetchQuery({ queryKey: key });
  await qc.invalidateQueries({ queryKey: key });
  read.mockRejectedValueOnce(new Error("offline"));
  await qc.fetchQuery({ queryKey: key }).catch(() => {});
  const then = vi.fn();
  afterReload(qc, key, then);
  expect(then).not.toHaveBeenCalled();
  await qc.fetchQuery({ queryKey: key });
  await vi.waitFor(() => expect(then).toHaveBeenCalledTimes(1));
  await qc.invalidateQueries({ queryKey: key });
  await qc.fetchQuery({ queryKey: key });
  expect(then).toHaveBeenCalledTimes(1);
});

it("待つのをやめたら、読めても知らせない", async () => {
  const qc = client(async () => "old");
  await qc.fetchQuery({ queryKey: key });
  await qc.invalidateQueries({ queryKey: key });
  const then = vi.fn();
  afterReload(qc, key, then)();
  await qc.fetchQuery({ queryKey: key });
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(then).not.toHaveBeenCalled();
});

it("まとめて待つときは、知らせたものを残さず、やめたあとは何も待たない", async () => {
  const qc = client(async () => "old");
  await qc.fetchQuery({ queryKey: key });
  const waiter = reloadWaiter(qc);
  const then = vi.fn();
  waiter.after(key, then);
  expect(then).toHaveBeenCalledTimes(1);
  expect(waiter.size).toBe(0);
  await qc.invalidateQueries({ queryKey: key });
  waiter.after(key, then);
  expect(waiter.size).toBe(1);
  await qc.fetchQuery({ queryKey: key });
  await vi.waitFor(() => expect(then).toHaveBeenCalledTimes(2));
  expect(waiter.size).toBe(0);

  await qc.invalidateQueries({ queryKey: key });
  waiter.after(key, then);
  waiter.stop();
  waiter.after(key, then);
  expect(waiter.size).toBe(0);
  await qc.fetchQuery({ queryKey: key });
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(then).toHaveBeenCalledTimes(2);
});
