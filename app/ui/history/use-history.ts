import { useCallback, useEffect, useRef, useState } from "react";
import { useApi, useAppEvent } from "../api";
import type { Dictation } from "../generated/bindings";

export const PAGE = 100;
/** Room for what arrives between two loads, so that the last rows do not drop out. */
const SPARE = 10;
/** The contract counts in 16 bits. */
const MOST = 65_535;

type Loaded = { search: string; items: Dictation[]; hasMore: boolean };

/**
 * The newest dictations that match, and more of them page by page. A change of the history loads
 * the same stretch again. Answers that arrive late are dropped.
 */
export function useHistory(search: string) {
  const api = useApi();
  const [data, setData] = useState<Loaded>();
  const [failed, setFailed] = useState(false);
  const latest = useRef(data);
  const turn = useRef(0);
  const isAdding = useRef(false);
  const wanted = useRef(search);

  const show = useCallback((next: Loaded) => {
    latest.current = next;
    setData(next);
  }, []);

  const reload = useCallback(async () => {
    turn.current += 1;
    const mine = turn.current;
    isAdding.current = false;
    const text = wanted.current;
    const shown = latest.current;
    const limit =
      shown?.search === text ? Math.min(Math.max(PAGE, shown.items.length + SPARE), MOST) : PAGE;
    const answer = await api.history({ search: text, limit });
    if (mine !== turn.current) return;
    setFailed(answer.status === "error");
    if (answer.status === "ok") {
      show({ search: text, items: answer.data.items, hasMore: answer.data.has_more });
    }
  }, [api, show]);

  const loadMore = useCallback(async () => {
    const shown = latest.current;
    const last = shown?.items.at(-1);
    if (isAdding.current || !shown?.hasMore || !last || shown.search !== wanted.current) return;
    isAdding.current = true;
    const mine = turn.current;
    const answer = await api.history({ search: shown.search, before: last.id, limit: PAGE });
    if (mine !== turn.current) return;
    isAdding.current = false;
    if (answer.status === "ok") {
      show({
        search: shown.search,
        items: [...shown.items, ...answer.data.items],
        hasMore: answer.data.has_more,
      });
    }
  }, [api, show]);

  useEffect(() => {
    wanted.current = search;
    void reload();
  }, [search, reload]);
  useAppEvent((event) => {
    if (event.kind === "history_changed") void reload();
  });

  return { data, failed, reload, loadMore };
}
