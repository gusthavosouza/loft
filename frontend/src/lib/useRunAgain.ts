import { useCallback, useSyncExternalStore } from "react";
import { api } from "./api";
import { errorText } from "./useAction";

/** Cancel and run again on a CI run, by its id. Kept for the page, not the button: opening or closing the run moves the
 *  button between the ticket's row and the run, and it stays pending there. */
type Asked = { busy: boolean; error: string | null };
const IDLE: Asked = { busy: false, error: null };
const asked = new Map<string, Asked>();
const listeners = new Set<() => void>();

function put(id: string, a: Asked) {
  asked.set(id, a);
  for (const l of listeners) l();
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => void listeners.delete(l);
};

/** `busy` from the click on: once the server took it, the new run replaces this one, so its button never comes back.
 *  Refused, `error` says why and it can be clicked again. */
export function useRunAgain(id: string) {
  const state = useSyncExternalStore(subscribe, () => asked.get(id) ?? IDLE);
  const run = useCallback(() => {
    if (asked.get(id)?.busy) return;
    put(id, { busy: true, error: null });
    api.runLoftCiAgain(id).catch((e) => put(id, { busy: false, error: errorText(e) }));
  }, [id]);
  return { ...state, run };
}
