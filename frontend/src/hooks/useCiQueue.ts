import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { useLiveConnection, useServerEvents, type ServerEvent } from "../lib/events";
import { errorText } from "../lib/useAction";

/** What `load` reads of Loft CI, read again as the server says its queue moved (and as the event stream comes back).
 *  Only the latest read counts. A read that fails keeps what is shown, if there is any; `retry` starts over. */
function useLoftCi<T>(load: () => Promise<T>) {
  const [value, setValue] = useState<T | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const latest = useRef(0);
  const reload = useCallback(() => {
    const n = ++latest.current;
    load().then(
      (v) => n === latest.current && (setValue(v), setFailed(null)),
      (e) => n === latest.current && setFailed(errorText(e)),
    );
  }, [load]);
  const live = useLiveConnection();
  useEffect(() => {
    reload();
    return () => void latest.current++;
  }, [reload, live]);
  useServerEvents(useCallback((e: ServerEvent) => (e.type === "loft_ci" || e.type === "resync") && reload(), [reload]));
  const retry = useCallback(() => {
    setFailed(null);
    reload();
  }, [reload]);
  return { value, failed: value ? null : failed, reload, retry };
}

const loadQueue = () => api.loftCiQueue();

/** Loft CI's queue, live. */
export function useCiQueue() {
  const { value: queue, ...read } = useLoftCi(loadQueue);
  return { queue, ...read };
}

/** The last 30 days of `project`'s Loft CI: a CI run that ends moves the queue, so it's read again then. */
export const useCiHistory = (project: string) => useLoftCi(useCallback(() => api.loftCiHistory(project), [project]));
