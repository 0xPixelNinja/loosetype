import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import type { Error as AppError, AppEvent } from "../generated/bindings";
import type { Api } from ".";

const ApiContext = createContext<Api | null>(null);

export const ApiProvider = ApiContext.Provider;

export function useApi(): Api {
  const api = useContext(ApiContext);
  if (!api) throw new Error("useApi needs an ApiProvider");
  return api;
}

export function useAppEvent(handler: (event: AppEvent) => void) {
  const api = useApi();
  const latest = useRef(handler);
  useEffect(() => {
    latest.current = handler;
  });
  useEffect(() => api.listen((event) => latest.current(event)), [api]);
}

type Answer<T> = { status: "ok"; data: T } | { status: "error"; error: AppError };

/**
 * Loads once, and again after each event named in `reloadOn`. Old answers that arrive late are
 * dropped. `load` must keep its identity between renders: a function outside the component, or
 * one from `useCallback`.
 */
export function useLoaded<T>(
  load: (api: Api) => Promise<Answer<T>>,
  reloadOn: readonly AppEvent["kind"][] = [],
) {
  const api = useApi();
  const [answer, setAnswer] = useState<Answer<T>>();
  const turn = useRef(0);
  const reload = useCallback(async () => {
    turn.current += 1;
    const mine = turn.current;
    const next = await load(api);
    if (mine === turn.current) setAnswer(next);
  }, [api, load]);
  useEffect(() => {
    void reload();
    return () => {
      turn.current += 1;
    };
  }, [reload]);
  useAppEvent((event) => {
    if (reloadOn.includes(event.kind)) void reload();
  });
  return {
    data: answer?.status === "ok" ? answer.data : undefined,
    error: answer?.status === "error" ? answer.error.code : undefined,
    reload,
  };
}
