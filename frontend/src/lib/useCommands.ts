import { useEffect, useState } from "react";
import { api, type Agent, type AgentCommand } from "./api";

/** The agent's commands; read again each time its run ends, as every run reports its list afresh, and when its harness
 * or model changes, which they follow. */
export function useCommands({ id, running, harness, model }: Agent): AgentCommand[] {
  const [list, setList] = useState<AgentCommand[]>([]);
  useEffect(() => {
    let stale = false;
    api.commands(id).then((l) => !stale && setList(l)).catch(() => {});
    return () => { stale = true; };
  }, [id, !!running, harness, model]);
  return list;
}
