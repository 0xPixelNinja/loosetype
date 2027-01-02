import type {
  AppEvent,
  BarState,
  Dictation,
  DictionaryDraft,
  DictionaryEntry,
  ErrorCode,
  FrameView,
  Grant,
  ListeningHint,
  ListSide,
  Pack,
  PackStatus,
  Platform,
  SettingChange,
  Settings,
  Shortcut,
  UpdateState,
} from "../generated/bindings";
import type { Api } from ".";

const SCENES = [
  "normal",
  "first_run",
  "empty",
  "window_changed",
  "no_access",
  "no_microphone",
  "language_missing",
  "password_field",
  "engine_crash",
  "offline",
  "no_sound",
  "time_almost_up",
  "busy",
  "update",
  "update_failed",
] as const;

export type Scene = (typeof SCENES)[number];

type FakeOptions = {
  scene?: Scene;
  platform?: Platform;
  settings?: Partial<Settings>;
  /** How long work and downloads take. Tests use 0. */
  pace?: number;
  /** Opening the system's settings gives the permission at once, which no real system does. */
  grantOnOpen?: boolean;
  /** A Mac before 27.3. */
  olderMac?: boolean;
  /** How long after the guide appears the user gives full access. Never, when left out. */
  grantAfter?: number;
  /** Where the guide is told the list is. */
  listSide?: ListSide;
  frame?: Partial<FrameView>;
};

const DAY = 86_400_000;
/** As in the contracts: `BAR_DONE_MS`, `BAR_ACTION_MS`, `CANCEL_KEEP_MS`, `MAX_WAITING`. */
const SHOW_DONE = 3_500;
const SHOW_ACTION = 8_000;
const CANCEL_KEEP = 1_000;
const MAX_WAITING = 3;
const ORIGINAL =
  "um so the meeting with Priya moved to thursday at three, can you uh bring the signed copies";
const CLEANED =
  "The meeting with Priya moved to Thursday at three. Can you bring the signed copies?";

const SHORTCUTS: Record<Platform, Shortcut[]> = {
  windows: [
    { modifiers: ["ctrl", "meta"], key: "" },
    { modifiers: [], key: "ControlRight" },
    { modifiers: [], key: "F9" },
  ],
  linux: ["ControlRight", "F9", "CapsLock"].map((key) => ({ modifiers: [], key })),
  mac: [
    { modifiers: ["alt"], key: "Space" },
    { modifiers: [], key: "MetaRight" },
    { modifiers: [], key: "F5" },
  ],
};

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const fail = (code: ErrorCode) => Promise.resolve({ status: "error" as const, error: { code } });

function isScene(name: string | null): name is Scene {
  return SCENES.some((scene) => scene === name);
}

const SIDES: readonly ListSide[] = ["left", "right", "up", "down", "nowhere"];

/**
 * `?scene=window_changed&platform=mac&lang=ar&theme=dark`. For full access also `&mac=older`,
 * `&setup=open`, `&grant_after=5` (seconds) and `&list=right`. The window itself takes
 * `&window=behind`, `maximized` or `fullscreen`.
 */
export function fakeFromAddress(search: string): Api {
  const query = new URLSearchParams(search);
  const scene = query.get("scene");
  const theme = query.get("theme");
  const settings: Partial<Settings> = { interface_language: query.get("lang") };
  if (theme === "light" || theme === "dark") settings.theme = theme;
  if (query.get("setup") === "open") settings.setup_done = false;
  const after = query.get("grant_after");
  const side = SIDES.find((known) => known === query.get("list"));
  return createFake({
    scene: isScene(scene) ? scene : "normal",
    platform: query.get("platform") === "mac" ? "mac" : "windows",
    settings,
    grantOnOpen: false,
    olderMac: query.get("mac") === "older",
    frame: {
      is_active: query.get("window") !== "behind",
      is_maximized: query.get("window") === "maximized",
      is_fullscreen: query.get("window") === "fullscreen",
    },
    ...(after ? { grantAfter: Number(after) * 1000 } : {}),
    ...(side ? { listSide: side } : {}),
  });
}

function dictation(index: number, age: number, app: string, text?: [string, string]): Dictation {
  const started_at = Date.now() - age;
  return {
    id: `fake-${String(index).padStart(6, "0")}`,
    started_at,
    duration_ms: 6_000,
    state: text ? "delivered" : "failed",
    language: "en",
    engine: "fake",
    pack: "example-en-uk",
    original: text?.[0] ?? null,
    cleaned: text?.[1] ?? null,
    app_id: `org.example.${app.toLowerCase()}`,
    app_name: app,
    delivery: text ? { kind: "read" } : null,
    error: text ? null : "microphone_lost",
    expires_at: started_at + 14 * DAY,
    has_audio: true,
  };
}

/** The size of a pack here, and of the larger and more accurate one. */
const PACK_BYTES = 32_000_000;
const LARGE_BYTES = 672_000_000;
const LARGE = "example-large";

function pack(id: string, languages: string[], bytes = PACK_BYTES): Pack {
  const size = { bytes, sha256: "0".repeat(64) };
  return {
    id,
    version: "1",
    kind: "speech",
    engine: "fake",
    min_engine_version: "0.1.0",
    languages,
    requires: [],
    files: [
      {
        role: "model",
        path: `${id}.bin`,
        urls: [`https://packs.example.org/v1/${id}.gz`],
        compression: "gzip",
        download: size,
        installed: size,
      },
    ],
    memory_mb: 145,
    licence: "Apache-2.0",
    credit: null,
  };
}

/** The whole app in memory, for building and testing screens in a plain browser. */
export function createFake(options: FakeOptions = {}): Api {
  const { scene = "normal", platform = "windows", pace = 1, grantOnOpen = true } = options;
  const nothing = scene === "empty" || scene === "first_run";
  const listeners = new Set<(event: AppEvent) => void>();
  const frameListeners = new Set<(view: FrameView) => void>();
  let frame: FrameView = {
    is_active: true,
    is_maximized: false,
    is_fullscreen: false,
    maximize: "away",
    ...options.frame,
  };
  const shortcuts = SHORTCUTS[platform];
  let settings: Settings = {
    setup_done: scene !== "first_run",
    interface_language: null,
    theme: "system",
    shortcut: shortcuts[0] ?? { modifiers: [], key: "F9" },
    press_mode: "hold",
    key_hints: true,
    dictation_languages: scene === "first_run" ? [] : ["en"],
    model: { kind: "automatic" },
    microphone: null,
    cleanup: "light",
    press_enter: false,
    read_nearby_text: true,
    retention_days: 14,
    bar_spot: "bottom_center",
    hide_idle_bar: false,
    crash_reports: "not_asked",
    start_at_login: true,
    sounds: true,
    auto_update: true,
    ...options.settings,
  };
  let bar: BarState = scene === "offline" ? { kind: "offline" } : { kind: "idle" };
  /** Goes up with each recording and each message, so that a late timer knows it is not wanted. */
  let turn = 0;
  let startedAt = 0;
  /** Finished recordings that are not delivered yet. */
  let waiting: number[] = [];
  let update: UpdateState = { kind: "none" };
  let nextId = 10;
  const deleted = new Map<string, Dictation>();
  let rows: Dictation[] = nothing
    ? []
    : [
        dictation(4, 2 * 3_600_000, "Mail", [ORIGINAL, CLEANED]),
        dictation(3, DAY, "Chat", ["um see you at the station", "See you at the station."]),
        dictation(2, 2 * DAY, "Notes"),
        dictation(1, 9 * DAY, "Documents", [
          "the trains to uh Gdańsk were late",
          "The trains to Gdańsk were late.",
        ]),
      ];
  let removedWord: DictionaryEntry | undefined;
  let words: DictionaryEntry[] = nothing
    ? []
    : [
        { ...word("Priya Raman"), id: 1 },
        { ...word("Reykjavík", "rake ya vick"), id: 2 },
      ];
  const packs = [
    pack("example-en-uk", ["en", "uk"]),
    pack("example-es-it-pt", ["es", "it", "pt"]),
    pack("example-fr-de", ["fr", "de"]),
    pack("example-ar", ["ar"]),
    pack("example-ja", ["ja"]),
    pack("example-hi", ["hi"]),
    /* Only a new user is offered it, so that the other screens stay as small as they were. */
    ...(scene === "first_run" ? [pack(LARGE, ["en", "es", "fr", "de", "pt"], LARGE_BYTES)] : []),
  ];
  const sizeOf = (id: string) => (id === LARGE ? LARGE_BYTES : PACK_BYTES);
  const status = new Map<string, PackStatus>(
    scene === "language_missing" || nothing
      ? []
      : [["example-en-uk", { kind: "installed", update_available: false }]],
  );
  const grants = new Map<string, Grant>();
  if (scene === "no_access") {
    grants.set("send_paste", { kind: "denied" });
    grants.set("read_context", { kind: "denied" });
  }
  let granting: ReturnType<typeof setTimeout> | undefined;

  function word(term: string, sounds_like: string | null = null): DictionaryEntry {
    return { id: 0, term, sounds_like, language: null, source: "user", created_at: Date.now() };
  }
  const emit = (event: AppEvent) => {
    for (const listener of listeners) listener(event);
  };
  const setBar = (state: BarState) => {
    bar = state;
    emit({ kind: "bar", state });
  };
  /** Shows a message, and after its time what comes next. */
  const show = (state: BarState, time = SHOW_ACTION) => {
    turn += 1;
    const mine = turn;
    setBar(state);
    setTimeout(() => {
      if (mine === turn) setBar({ kind: waiting.length > 0 ? "working" : "idle" });
    }, time * pace);
  };
  const setPack = (id: string, next: PackStatus) => {
    status.set(id, next);
    emit({ kind: "pack", progress: { id, status: next } });
  };
  const speak = (mine: number, step: number) => {
    if (mine !== turn || bar.kind !== "listening") return;
    const wave = Math.sin(step * 0.37) * 40 + Math.sin(step * 0.61) * 30 + 35;
    emit({
      kind: "level",
      percent: scene === "no_sound" ? 0 : Math.round(Math.min(100, Math.max(0, wave))),
    });
    setTimeout(() => speak(mine, step + 1), 50);
  };
  const hints: Partial<Record<Scene, ListeningHint>> = {
    no_sound: { kind: "no_sound", microphone: "Built-in microphone" },
    time_almost_up: { kind: "time_almost_up" },
  };
  const spokenLanguage = () => settings.dictation_languages[0] ?? "en";
  const findPack = (id: string) => packs.some((p) => p.id === id);
  const repeated = (draft: DictionaryDraft, except?: number) =>
    !draft.term.trim() ||
    words.some((w) => w.id !== except && w.term.toLowerCase() === draft.term.trim().toLowerCase());
  /* As the app does: the usual pack of each language first, then the larger ones. */
  const recommend = (languages: string[]) => {
    const able = (language: string) =>
      packs.filter((p) => p.languages.includes(language.split("-")[0] ?? language));
    const usual = languages.flatMap((language) => able(language)[0]?.id ?? []);
    const larger = languages.flatMap((language) =>
      able(language)
        .slice(1)
        .map(({ id }) => id),
    );
    return [...new Set([...usual, ...larger])];
  };

  const setUpdate = (state: UpdateState) => {
    update = state;
    emit({ kind: "update", state });
  };
  const downloadUpdate = (percent: number) => {
    if (percent < 100) {
      setUpdate({ kind: "downloading", percent });
      setTimeout(() => downloadUpdate(percent + 20), 400 * pace);
    } else if (scene === "update_failed") setUpdate({ kind: "failed", code: "download_failed" });
    else setUpdate({ kind: "ready", version: "0.2.0" });
  };

  const finish = (mine: number, language: string) => {
    if (!waiting.includes(mine)) return;
    waiting = waiting.filter((other) => other !== mine);
    nextId += 1;
    const row = { ...dictation(nextId, 0, "Mail", [ORIGINAL, CLEANED]), language };
    const { id } = row;
    let state: BarState = {
      kind: "typed",
      id,
      can_use_original: settings.cleanup === "light",
    };
    if (scene === "engine_crash") {
      state = { kind: "failed", id, code: "engine_crashed" };
      Object.assign(row, { state: "failed", original: null, cleaned: null, delivery: null });
      row.error = "engine_crashed";
    } else if (scene === "window_changed" || scene === "no_access") {
      state = { kind: "copied", id, reason: scene };
      row.delivery = { kind: "copied_only", reason: scene };
    }
    if (settings.retention_days > 0 || state.kind === "failed") rows = [row, ...rows];
    if (bar.kind !== "listening") show(state, state.kind === "typed" ? SHOW_DONE : SHOW_ACTION);
    emit({ kind: "history_changed" });
  };

  return {
    listen(handler) {
      listeners.add(handler);
      return () => listeners.delete(handler);
    },
    listenGuide: () => () => {},
    listenFrame(handler) {
      frameListeners.add(handler);
      return () => frameListeners.delete(handler);
    },
    frameView: () => ok(frame),
    actOnWindow(action) {
      if (action === "maximize") {
        frame = { ...frame, is_maximized: !frame.is_maximized };
        for (const listener of frameListeners) listener(frame);
      }
      return ok(null);
    },
    placeMaximize: () => ok(null),
    guideView: () => ok({ is_split: !options.olderMac, list_side: options.listSide ?? "nowhere" }),
    watchAccess(on) {
      clearTimeout(granting);
      if (on && options.grantAfter !== undefined) {
        granting = setTimeout(() => void this.requestPermission("send_paste"), options.grantAfter);
      }
      return ok(null);
    },
    closeGuide: () => ok(null),
    sizeGuide: () => ok(null),
    recordingUrl: () =>
      "data:audio/wav;base64,UklGRiQAAABXQVZFZm10IBAAAAABAAEAgD4AAAB9AAACABAAZGF0YQAAAAA=",
    placeBar: () => ok(null),
    dragBar: () => ok(null),
    appInfo: () =>
      ok({
        version: "0.1.0",
        api_version: 1,
        platform,
        suggested_shortcuts: shortcuts,
        memory_mb: 8_192,
      }),
    settings: () => ok(settings),
    changeSetting(change: SettingChange) {
      settings = { ...settings, [change.name]: change.value };
      emit({ kind: "settings", settings });
      if (bar.kind === "listening" && bar.language !== spokenLanguage()) {
        setBar({ ...bar, language: spokenLanguage() });
      }
      return ok(settings);
    },
    loginBlocked: () => ok(false),
    shortcutProblem: () => ok(null),
    pauseShortcuts: () => ok(null),
    barState: () => ok(bar),
    startDictation(press_to_stop) {
      if (bar.kind === "listening") return fail("busy");
      if (scene === "busy" || waiting.length >= MAX_WAITING) {
        show({ kind: "busy" }, SHOW_DONE);
        return fail("busy");
      }
      const language = spokenLanguage();
      if (scene === "no_microphone") show({ kind: scene });
      else if (scene === "password_field") show({ kind: scene }, SHOW_DONE);
      else if (scene === "language_missing") show({ kind: scene, language });
      else {
        turn += 1;
        startedAt = Date.now();
        const hint = hints[scene] ?? null;
        setBar({ kind: "listening", language, press_to_stop, hint });
        speak(turn, 0);
      }
      return ok(null);
    },
    keepListening() {
      if (bar.kind === "listening") setBar({ ...bar, press_to_stop: true });
      return ok(null);
    },
    stopDictation() {
      if (bar.kind !== "listening") return ok(null);
      const mine = turn;
      waiting = [...waiting, mine];
      setBar({ kind: "working" });
      const language = spokenLanguage();
      setTimeout(() => finish(mine, language), 950 * pace);
      return ok(null);
    },
    cancelDictation() {
      if (bar.kind !== "listening") {
        if (waiting.length === 0) return ok(null);
        waiting = waiting.slice(0, -1);
      }
      if (Date.now() - startedAt < CANCEL_KEEP) {
        show({ kind: "idle" }, 0);
        return ok(null);
      }
      nextId += 1;
      const row = {
        ...dictation(nextId, 0, "Mail", [ORIGINAL, CLEANED]),
        language: spokenLanguage(),
      };
      deleted.set(row.id, row);
      show({ kind: "cancelled", id: row.id });
      return ok(null);
    },
    async undoCancel(id) {
      const undone = await this.undoDelete(id);
      if (undone.status === "error") return undone;
      await this.retryDictation(id, null);
      show({ kind: "copied", id, reason: "requested" });
      return ok(null);
    },
    useOriginal(id) {
      setBar({ kind: "typed", id, can_use_original: false });
      return ok(null);
    },
    openBarMenu: () => ok(null),
    history({ search, before, limit }) {
      const wanted = search.toLowerCase();
      const found = rows.filter(
        (row) =>
          (!before || row.id < before) &&
          (row.cleaned ?? row.original ?? "").toLowerCase().includes(wanted),
      );
      return ok({ items: found.slice(0, limit), has_more: found.length > limit });
    },
    dictation(id) {
      const row = rows.find((r) => r.id === id);
      return row ? ok(row) : fail("not_found");
    },
    copyText: () => ok(null),
    retryDictation(id, language) {
      rows = rows.map((row) =>
        row.id === id
          ? {
              ...row,
              state: "delivered",
              language: language ?? row.language ?? null,
              original: ORIGINAL,
              cleaned: CLEANED,
              error: null,
              delivery: { kind: "copied_only", reason: "requested" },
            }
          : row,
      );
      emit({ kind: "history_changed" });
      return ok(null);
    },
    deleteDictation(id) {
      const row = rows.find((r) => r.id === id);
      if (!row) return fail("not_found");
      deleted.set(id, row);
      rows = rows.filter((r) => r !== row);
      emit({ kind: "history_changed" });
      return ok(null);
    },
    undoDelete(id) {
      const row = deleted.get(id);
      if (!row) return fail("not_found");
      deleted.delete(id);
      rows = [...rows, row].sort((a, b) => b.started_at - a.started_at);
      emit({ kind: "history_changed" });
      return ok(null);
    },
    deleteHistory() {
      rows = [];
      deleted.clear();
      emit({ kind: "history_changed" });
      return ok(null);
    },
    contextRead: () => ok({ kind: "text", before: "Hi Priya Raman, ", selected: "", after: "" }),
    countExpired: (days) =>
      ok(rows.filter((row) => row.started_at + days * DAY <= Date.now()).length),
    dictionary: () => ok(words),
    addWord(draft) {
      if (repeated(draft)) return fail("invalid_input");
      nextId += 1;
      const entry = { ...word(draft.term.trim()), ...draft, id: nextId };
      words = [...words, entry];
      emit({ kind: "dictionary_changed" });
      return ok(entry);
    },
    changeWord(id, draft) {
      if (repeated(draft, id)) return fail("invalid_input");
      const old = words.find((w) => w.id === id);
      if (!old) return fail("not_found");
      const entry = { ...old, ...draft };
      words = words.map((w) => (w === old ? entry : w));
      emit({ kind: "dictionary_changed" });
      return ok(entry);
    },
    removeWord(id) {
      removedWord = words.find((w) => w.id === id);
      words = words.filter((w) => w.id !== id);
      emit({ kind: "dictionary_changed" });
      return ok(null);
    },
    undoRemoveWord(id) {
      if (removedWord?.id !== id) return fail("not_found");
      if (repeated(removedWord)) return fail("invalid_input");
      words = [...words, removedWord].sort((a, b) => a.id - b.id);
      removedWord = undefined;
      emit({ kind: "dictionary_changed" });
      return ok(null);
    },
    packs() {
      const recommended = recommend(settings.dictation_languages);
      return ok(
        packs.map((p) => ({
          pack: p,
          status: status.get(p.id) ?? { kind: "available" as const },
          download_bytes: sizeOf(p.id),
          recommended: recommended.includes(p.id),
        })),
      );
    },
    recommendPacks: (languages) => ok(recommend(languages)),
    downloadPack(id) {
      if (!findPack(id)) return fail("not_found");
      const total_bytes = sizeOf(id);
      const step = (percent: number) => {
        if (percent > 0 && status.get(id)?.kind !== "downloading") return;
        if (scene === "offline" && percent >= 48) {
          setPack(id, { kind: "stopped", code: "offline", percent, retrying: true });
        } else if (percent >= 100) {
          setPack(id, { kind: "installed", update_available: false });
        } else {
          setPack(id, {
            kind: "downloading",
            done_bytes: (total_bytes * percent) / 100,
            total_bytes,
          });
          setTimeout(() => step(percent + 4), stepTime * pace);
        }
      };
      /* A larger pack takes longer. */
      const stepTime = 120 * Math.max(1, total_bytes / 100_000_000);
      step(0);
      return ok(null);
    },
    cancelDownload(id) {
      if (!findPack(id)) return fail("not_found");
      setPack(id, { kind: "available" });
      return ok(null);
    },
    removePack(id) {
      if (!findPack(id)) return fail("not_found");
      setPack(id, { kind: "available" });
      return ok(null);
    },
    microphones: () =>
      ok(
        scene === "no_microphone"
          ? []
          : [
              {
                id: "built-in",
                name: "Built-in microphone",
                is_default: true,
                is_bluetooth: false,
                is_built_in: true,
              },
              {
                id: "usb-headset",
                name: "USB headset",
                is_default: false,
                is_bluetooth: false,
                is_built_in: false,
              },
            ],
      ),
    permissions: () =>
      ok(
        (
          [
            "microphone",
            "global_shortcut",
            "modifier_shortcut",
            "send_paste",
            "read_context",
          ] as const
        ).map((capability) => ({
          capability,
          grant: grants.get(capability) ?? { kind: "granted" as const },
        })),
      ),
    requestPermission(capability) {
      grants.set(capability, { kind: "granted" });
      emit({ kind: "permissions_changed" });
      return ok(null);
    },
    openPermissionSettings(capability) {
      return grantOnOpen || capability === "microphone"
        ? this.requestPermission(capability)
        : ok(null);
    },
    openScreen(screen) {
      emit({ kind: "open", screen });
      return ok(null);
    },
    updateState: () => ok(update),
    checkForUpdate() {
      const found = scene === "update" || scene === "update_failed";
      if (found && (update.kind === "none" || update.kind === "failed")) downloadUpdate(0);
      return ok(update);
    },
    restartToUpdate() {
      if (update.kind !== "ready") return fail("not_found");
      if (bar.kind === "listening" || waiting.length > 0) return fail("busy");
      setUpdate({ kind: "none" });
      return ok(null);
    },
    restart() {
      if (bar.kind === "listening" || waiting.length > 0) return fail("busy");
      return ok(null);
    },
    reportProblem: () => ok(null),
  };
}
