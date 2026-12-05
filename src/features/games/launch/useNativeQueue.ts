import { useRef } from "react";

export type Enqueue = <T>(task: () => Promise<T>) => Promise<T>;

/** Native checks share one lifecycle: requests are serialized, never issued in parallel. */
export function useNativeQueue(): Enqueue {
  const queue = useRef<Promise<unknown>>(Promise.resolve());

  return function enqueue<T>(task: () => Promise<T>): Promise<T> {
    const next = queue.current.then(task, task);
    queue.current = next.catch(() => undefined);
    return next;
  };
}
