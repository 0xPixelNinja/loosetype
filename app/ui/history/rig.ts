import type { Api } from "../api";
import { createFake } from "../api/fake";
import type { AppEvent, Dictation, Settings } from "../generated/bindings";

const DAY = 86_400_000;

export function row(id: string, text: string | null, more: Partial<Dictation> = {}): Dictation {
  const started_at = more.started_at ?? Date.now() - 60_000;
  return {
    id,
    started_at,
    duration_ms: 6_000,
    state: text ? "delivered" : "failed",
    language: "en",
    original: text,
    cleaned: null,
    app_name: "Mail",
    error: null,
    expires_at: started_at + 14 * DAY,
    has_audio: true,
    ...more,
  };
}

/** The fake app with a history of the test's own, newest first. */
export function createRig(rows: Dictation[], settings: Partial<Settings> = {}) {
  const fake = createFake({ pace: 0, settings });
  const handlers = new Set<(event: AppEvent) => void>();
  const deleted = new Map<string, Dictation>();
  let kept = rows;
  const emit = (event: AppEvent) => {
    for (const handler of handlers) handler(event);
  };
  const changed = (next: Dictation[]) => {
    kept = next.toSorted((a, b) => b.started_at - a.started_at);
    emit({ kind: "history_changed" });
  };
  const done = () => Promise.resolve({ status: "ok" as const, data: null });
  const api: Api = {
    ...fake,
    listen(handler) {
      handlers.add(handler);
      const stop = fake.listen(handler);
      return () => {
        handlers.delete(handler);
        stop();
      };
    },
    history({ search, before, limit }) {
      const from = before ? kept.findIndex((item) => item.id === before) + 1 : 0;
      const found = kept
        .slice(from)
        .filter((item) =>
          (item.cleaned ?? item.original ?? "").toLowerCase().includes(search.toLowerCase()),
        );
      return Promise.resolve({
        status: "ok",
        data: { items: found.slice(0, limit), has_more: found.length > limit },
      });
    },
    deleteDictation(id) {
      const gone = kept.find((item) => item.id === id);
      if (gone) deleted.set(id, gone);
      changed(kept.filter((item) => item !== gone));
      return done();
    },
    undoDelete(id) {
      const back = deleted.get(id);
      if (back) changed([...kept, back]);
      return done();
    },
    deleteHistory() {
      changed([]);
      return done();
    },
    retryDictation() {
      return done();
    },
  };
  return {
    api,
    emit,
    add: (item: Dictation) => changed([item, ...kept]),
    replace: (item: Dictation) =>
      changed(kept.map((other) => (other.id === item.id ? item : other))),
  };
}
