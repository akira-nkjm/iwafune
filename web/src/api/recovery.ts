import { useSyncExternalStore } from "react";

/** 版ずれからの回復（設計の読み直し）の最中の数。画面が「読み直しています」を出すために見る */
let active = 0;
const listeners = new Set<() => void>();

function notify() {
  for (const l of listeners) l();
}

/** 版ずれからの回復の作業を、その間だけ「回復中」として数える */
export async function recovering<T>(work: () => Promise<T>): Promise<T> {
  active += 1;
  notify();
  try {
    return await work();
  } finally {
    active -= 1;
    notify();
  }
}

/** 版ずれからの回復の最中か */
export function useRecovering(): boolean {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => active > 0,
    () => false,
  );
}
