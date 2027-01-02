import { useState } from "react";
import { useApi } from "../api";
import type { AppInfo, SettingChange, Settings } from "../generated/bindings";

/** Saves one setting and remembers which one could not be saved. */
export function useSave() {
  const api = useApi();
  const [notSaved, setNotSaved] = useState<SettingChange["name"]>();
  const save = async (change: SettingChange) => {
    const answer = await api.changeSetting(change);
    setNotSaved(answer.status === "ok" ? undefined : change.name);
    return answer;
  };
  return { save, notSaved, setNotSaved };
}

export type GroupProps = ReturnType<typeof useSave> & { settings: Settings; info: AppInfo };
