import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nextProvider } from "react-i18next";
import { beforeEach, expect, test, vi } from "vitest";
import { type Api, ApiProvider } from "../api";
import { createFake, type Scene } from "../api/fake";
import type {
  AppEvent,
  Capability,
  Device,
  Grant,
  Platform,
  Settings,
} from "../generated/bindings";
import { createI18n, direction, LONG, languages } from "../i18n";
import { Setup } from "./setup";

beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("matchMedia", () => ({ matches: false }));
  Element.prototype.animate = vi.fn(() => ({ cancel: vi.fn() }) as unknown as Animation);
  Element.prototype.setPointerCapture = vi.fn();
});

type Options = {
  scene?: Scene;
  platform?: Platform;
  pace?: number;
  settings?: Partial<Settings>;
};

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });

/** The fake, with what a test wants to be different, and a way to tell the screen about it. */
function app({ scene = "first_run", platform = "windows", pace = 0, settings = {} }: Options = {}) {
  const fake = createFake({ scene, platform, pace, settings });
  const listeners = new Set<(event: AppEvent) => void>();
  const grants = new Map<Capability, Grant>();
  const mics: { list?: Device[] } = {};
  const api: Api = {
    ...fake,
    listen(handler) {
      listeners.add(handler);
      const stop = fake.listen(handler);
      return () => {
        listeners.delete(handler);
        stop();
      };
    },
    async permissions() {
      const answer = await fake.permissions();
      if (answer.status === "error") return answer;
      return ok(
        answer.data.map((status) => ({
          ...status,
          grant: grants.get(status.capability) ?? status.grant,
        })),
      );
    },
    microphones: () => (mics.list ? ok(mics.list) : fake.microphones()),
  };
  const emit = (event: AppEvent) =>
    act(() => {
      for (const listener of listeners) listener(event);
    });
  return { api, grants, mics, emit };
}

function show(api: Api, language = "en") {
  document.documentElement.lang = language;
  document.documentElement.dir = direction(language);
  return render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <Setup />
      </I18nextProvider>
    </ApiProvider>,
  );
}

const heading = (name: string) => screen.findByRole("heading", { level: 1, name });
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const press = async (name: string | RegExp) => userEvent.click(await button(name));
const search = () => screen.getByRole("combobox", { name: "Search languages" });
const choose = async (name: RegExp) => {
  await userEvent.click(await screen.findByRole("combobox", { name: "Search languages" }));
  await userEvent.click(await screen.findByRole("option", { name }));
};
const chosen = () => [...document.querySelectorAll(".setup-tag")].map((tag) => tag.textContent);
const step = (name: RegExp) =>
  screen
    .getAllByRole("button", { name })
    .find((b) => b.classList.contains("k-step")) as HTMLElement;
const settingsOf = async (api: Api) => {
  const answer = await api.settings();
  if (answer.status === "error") throw new Error(answer.error.code);
  return answer.data;
};

test("goes from the first question to the app", async () => {
  const { api } = app();
  show(api);
  await heading("Which languages do you speak?");
  expect(chosen()).toEqual(["English"]);
  await press("Download 32 MB");
  await screen.findByText("The download has started. You can go on.");
  await screen.findByText("Downloaded");
  await press("Continue");

  await heading("Let Loosetype hear you");
  await screen.findByText("Your microphone is ready");
  await press("Continue");

  await heading("Say one sentence");
  const field = screen.getByRole("textbox", { name: "Your text" }) as HTMLInputElement;
  await waitFor(() => expect(document.activeElement).toBe(field));
  const described = (field.getAttribute("aria-describedby") ?? "")
    .split(" ")
    .map((id) => document.getElementById(id)?.textContent);
  expect(described).toEqual([
    "Hold Ctrl + Win or the small block, and read this aloud.",
    "The meeting with Priya moved to Thursday at three. Can you bring the signed copies?",
  ]);
  expect(screen.queryByRole("button", { name: "Finish" })).toBeNull();
  const talk = await button("Hold and talk");
  await userEvent.click(talk);
  expect(document.activeElement).toBe(field);
  await press("Press again to type");
  await waitFor(() => expect(field.value).toMatch(/^The meeting with Priya/));
  await screen.findByText("It works like this everywhere.");
  await press("Finish");

  await heading("Setup is finished");
  screen.getByText("Ctrl + Win");
  screen.getByText("It starts with your computer. You can change that in Settings.");
  for (const name of ["Send reports", "Do not send"]) {
    expect((await button(name)).getAttribute("aria-pressed")).toBe("false");
  }
  await press("Do not send");
  expect((await settingsOf(api)).crash_reports).toBe("no");
  expect((await button("Do not send")).getAttribute("aria-pressed")).toBe("true");
  await press("Open Loosetype");
  await waitFor(async () => expect((await settingsOf(api)).setup_done).toBe(true));
});

test("does not claim to start with the computer when that is off", async () => {
  const { api } = app({
    scene: "normal",
    settings: { setup_done: false, crash_reports: "yes", start_at_login: false },
  });
  show(api);
  await press("Hold and talk");
  await press("Press again to type");
  await press("Finish");
  await heading("Setup is finished");
  expect(screen.queryByText(/starts with your computer/)).toBeNull();
});

test("asks for a language before it downloads, and saves the choice", async () => {
  const { api } = app();
  show(api);
  await press("Remove English");
  /* The focus goes back to the field, which opens its list. */
  expect(document.activeElement).toBe(search());
  await userEvent.keyboard("{Escape}");
  expect((await button("Choose a language")).getAttribute("aria-disabled")).toBe("true");
  await choose(/Deutsch/);
  await choose(/Français/);
  expect(chosen()).toEqual(["Deutsch", "Français"]);
  await press("Download 32 MB");
  await screen.findByText("Downloaded");
  expect((await settingsOf(api)).dictation_languages).toEqual(["de", "fr"]);
});

const larger = (name: RegExp) => screen.findByRole("checkbox", { name });
const LARGER = /^Fewer mistakes in English, 672 MB more$/;

test("downloads only the small pack unless more is asked for", async () => {
  const { api } = app();
  const download = vi.spyOn(api, "downloadPack");
  show(api);
  expect(((await larger(LARGER)) as HTMLInputElement).checked).toBe(false);
  await press("Download 32 MB");
  await screen.findByText("Downloaded");
  expect(download.mock.calls).toEqual([["example-en-uk"]]);
  /* It is still offered, and fetched by itself. */
  await userEvent.click(await larger(LARGER));
  await press("Download 672 MB");
  await waitFor(() => expect(screen.queryByRole("checkbox")).toBeNull());
  expect(download.mock.calls).toEqual([["example-en-uk"], ["example-large"]]);
});

test("shows one download over everything, and lets the practice start with the small pack", async () => {
  const { api } = app({ pace: 1 });
  show(api);
  await userEvent.click(await larger(LARGER));
  await press("Download 704 MB");
  await waitFor(async () => {
    const answer = await api.packs();
    if (answer.status === "error") throw new Error(answer.error.code);
    expect(answer.data.find((v) => v.pack.id === "example-en-uk")?.status.kind).toBe("installed");
  });
  /* The small one is here, the larger one is not. */
  expect(screen.queryByText("Downloaded")).toBeNull();
  screen.getByRole("progressbar", { name: "Download" });
  await press("Continue");
  await press("Continue");
  await heading("Say one sentence");
  screen.getByRole("textbox", { name: "Your text" });
});

test("fetches the small pack before the larger one", async () => {
  const { api } = app({ pace: 1000 });
  const download = vi.spyOn(api, "downloadPack");
  show(api);
  await userEvent.click(await larger(LARGER));
  await press("Download 704 MB");
  await waitFor(() => expect(download.mock.calls).toEqual([["example-en-uk"], ["example-large"]]));
  const box = (await larger(LARGER)) as HTMLInputElement;
  await waitFor(() => expect(box.disabled).toBe(true));
  expect(box.checked).toBe(true);
});

test("names the chosen languages that the larger pack is for", async () => {
  const { api } = app();
  show(api);
  await choose(/Français/);
  await choose(/العربية/);
  await larger(/^Fewer mistakes in English and French, 672 MB more$/);
  await press("Remove English");
  await press("Remove Français");
  expect(screen.queryByRole("checkbox")).toBeNull();
});

test("finds a language by either name or its tag, with the keyboard alone", async () => {
  const { api } = app();
  show(api);
  await heading("Which languages do you speak?");
  const field = search();
  const options = () => screen.queryAllByRole("option").map((option) => option.textContent);
  for (const typed of ["Deutsch", "German", "de"]) {
    await userEvent.clear(field);
    await userEvent.type(field, typed);
    expect(options()).toContain("DeutschGerman");
  }
  await userEvent.keyboard("{ArrowDown}{Enter}");
  expect(chosen()).toEqual(["English", "Deutsch"]);
  expect((field as HTMLInputElement).value).toBe("");
  screen.getByText("Deutsch added");
  /* The chosen ones are not offered again. */
  await userEvent.type(field, "Deutsch");
  expect(screen.queryAllByRole("option", { name: /Deutsch/ })).toEqual([]);
  screen.getByText("No language found");
  await userEvent.keyboard("{Escape}");
  await userEvent.tab();
  await userEvent.keyboard("{Delete}");
  expect(chosen()).toEqual(["Deutsch"]);
});

test("goes on while the download runs, and waits for it at the practice", async () => {
  const { api } = app({ pace: 1000 });
  show(api);
  await press("Download 32 MB");
  await screen.findByRole("progressbar", { name: "Download" });
  await press("Continue");
  await heading("Let Loosetype hear you");
  await press("Continue");
  await heading("Say one sentence");
  screen.getByText(/Ready when the download finishes, 0%/);
  expect(screen.queryByRole("textbox")).toBeNull();
});

test("says that it is offline, and tries again on the same step", async () => {
  const { api } = app({ scene: "offline", settings: { setup_done: false } });
  const download = vi.spyOn(api, "downloadPack");
  show(api);
  /* The offline scene already has English, so the practice is where it resumes. */
  await waitFor(() => expect(step(/Languages/)).toBeTruthy());
  await userEvent.click(step(/Languages/));
  await choose(/Deutsch/);
  await press("Download 32 MB");
  await screen.findByText(
    "You are offline. What you have is kept. The download goes on by itself.",
  );
  await press("Try again");
  expect(download.mock.calls).toEqual([["example-fr-de"], ["example-fr-de"]]);
  await press("Continue");
  await heading("Let Loosetype hear you");
});

test.each([
  ["disk_full", "The disk is full. What you have is kept."],
  ["hash_mismatch", "The download stopped. What you have is kept."],
] as const)("explains a download stopped by %s", async (code, text) => {
  const { api } = app({ settings: { dictation_languages: ["en"] } });
  const packs = api.packs;
  api.packs = async () => {
    const answer = await packs();
    if (answer.status === "error") return answer;
    return ok(
      answer.data.map((view) =>
        view.pack.id === "example-en-uk"
          ? { ...view, status: { kind: "stopped" as const, code, percent: 40, retrying: false } }
          : view,
      ),
    );
  };
  show(api);
  await waitFor(() => expect(step(/Languages/)).toBeTruthy());
  await userEvent.click(step(/Languages/));
  await screen.findByText(text);
});

test("asks for the microphone only on the button, and notices the answer", async () => {
  const { api, grants, emit } = app({ settings: { dictation_languages: ["en"] } });
  grants.set("microphone", { kind: "unknown" });
  const request = vi.spyOn(api, "requestPermission").mockImplementation(() => ok(null));
  const packs = await api.downloadPack("example-en-uk");
  expect(packs.status).toBe("ok");
  show(api);
  await heading("Let Loosetype hear you");
  expect(request).not.toHaveBeenCalled();
  await press("Allow microphone");
  expect(request).toHaveBeenCalledWith("microphone");
  grants.set("microphone", { kind: "granted" });
  emit({ kind: "permissions_changed" });
  await screen.findByText("Your microphone is ready");
});

test("leads to the settings when the microphone was refused", async () => {
  const { api, grants } = app({ scene: "normal", settings: { setup_done: false } });
  grants.set("microphone", { kind: "denied" });
  const open = vi.spyOn(api, "openPermissionSettings").mockImplementation(() => ok(null));
  show(api);
  await heading("Let Loosetype hear you");
  screen.getByText("Microphone access is off.");
  await press("Open settings");
  expect(open).toHaveBeenCalledWith("microphone");
});

test("says that there is no microphone until one is connected", async () => {
  const { api, mics, emit } = app({ scene: "no_microphone", settings: { setup_done: false } });
  await api.changeSetting({ name: "dictation_languages", value: ["en"] });
  await api.downloadPack("example-en-uk");
  show(api);
  await heading("Let Loosetype hear you");
  screen.getByText("No microphone. Connect one.");
  mics.list = [
    { id: "usb", name: "Desk mic", is_default: true, is_bluetooth: false, is_built_in: false },
  ];
  emit({ kind: "microphones_changed" });
  await screen.findByText("Your microphone is ready");
  await userEvent.click(screen.getByRole("button", { name: /Microphone.*Automatic|Automatic/ }));
  await userEvent.click(await screen.findByRole("option", { name: "Desk mic" }));
  await waitFor(async () => expect((await settingsOf(api)).microphone).toBe("usb"));
});

test.each([
  ["none is connected", "no_microphone", "No microphone. Connect one."],
  ["it was refused", "normal", "Microphone access is off."],
] as const)("can be finished without a microphone when %s", async (_, scene, problem) => {
  const { api, grants } = app({ scene, settings: { setup_done: false } });
  if (scene === "normal") grants.set("microphone", { kind: "denied" });
  await api.changeSetting({ name: "dictation_languages", value: ["en"] });
  await api.downloadPack("example-en-uk");
  show(api);
  await heading("Let Loosetype hear you");
  await press("Continue");
  await heading("Say one sentence");
  await screen.findByText(problem);
  expect(screen.queryByRole("textbox")).toBeNull();
  await press("Finish");
  await heading("Setup is finished");
  await press("Open Loosetype");
  await waitFor(async () => expect((await settingsOf(api)).setup_done).toBe(true));
});

const onMac = () => app({ scene: "no_access", platform: "mac", settings: { setup_done: false } });

test("opens the Mac settings and notices by itself that access was given", async () => {
  const { api } = onMac();
  const open = vi.spyOn(api, "openPermissionSettings").mockImplementation(() => ok(null));
  show(api);
  await heading("Let it type for you");
  expect(screen.queryByText("Monitor Everything You Do")).toBeNull();
  await press("Open Mac settings");
  expect(open).toHaveBeenCalledWith("send_paste");
  await screen.findByText("Monitor Everything You Do");
  await act(() => api.requestPermission("send_paste"));
  await screen.findByText("Loosetype can type for you.");
  expect(screen.queryByText("Monitor Everything You Do")).toBeNull();
  await press("Continue");
  await heading("Say one sentence");
});

test("pasting by hand is a normal choice", async () => {
  const { api } = onMac();
  show(api);
  await press("Paste with Cmd+V");
  await heading("Say one sentence");
  expect(step(/Full access/).textContent).toContain("Cmd+V");
  await press("Hold and talk");
  await press("Press again to type");
  await screen.findByText("Paste it with Cmd+V.");
  await press("Finish");
  await heading("Setup is finished");
  screen.getByText(/Then paste with Cmd\+V\./);
});

test("has no access step on Windows", async () => {
  const { api } = app({ scene: "no_access", settings: { setup_done: false } });
  show(api);
  await heading("Say one sentence");
  expect(screen.queryByRole("button", { name: /Full access/ })).toBeNull();
});

test("the Mac asks for access again after a restart, and can be left by hand", async () => {
  const { api } = onMac();
  const first = show(api);
  await press("Paste with Cmd+V");
  first.unmount();
  show(api);
  await heading("Let it type for you");
  await press("Paste with Cmd+V");
  await heading("Say one sentence");
});

const toTheEnd = async () => {
  await press("Hold and talk");
  await press("Press again to type");
  await press("Finish");
  await heading("Setup is finished");
};

test("shows what is in a report and gives the focus back", async () => {
  const { api } = app({ scene: "normal", settings: { setup_done: false } });
  show(api);
  await toTheEnd();
  const link = await button("What is in a report");
  await userEvent.click(link);
  const dialog = screen.getByRole("dialog", { name: "What is in a report" });
  expect(dialog.textContent).toContain("Your voice and dictations");
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  await waitFor(() => expect(document.activeElement).toBe(link));
});

test("opens the app without an answer about crash reports", async () => {
  const { api } = app({ scene: "normal", settings: { setup_done: false } });
  show(api);
  expect(screen.queryByRole("button", { name: /Crash reports/ })).toBeNull();
  await toTheEnd();
  await press("Open Loosetype");
  await waitFor(async () => expect((await settingsOf(api)).setup_done).toBe(true));
  expect((await settingsOf(api)).crash_reports).toBe("not_asked");
});

const where = () => document.querySelector(".setup-key p")?.textContent;

test("shows where the key is, and takes another one on the practice", async () => {
  const { api } = app({
    scene: "normal",
    settings: { setup_done: false, shortcut: { modifiers: [], key: "ControlRight" } },
  });
  const pause = vi.spyOn(api, "pauseShortcuts");
  show(api);
  await heading("Say one sentence");
  expect(where()).toBe("The Ctrl key to the right of the space bar");
  expect(document.querySelector(".setup-keys-name")?.textContent).toBe("Ctrl");
  const field = screen.getByRole("textbox", { name: "Your text" });
  await press("Use another key");
  await press("Record a key");
  expect(pause).toHaveBeenCalledWith(true);
  /* The keyboard of user-event has no right Alt. */
  fireEvent.keyDown(window, { code: "AltRight", key: "Alt" });
  fireEvent.keyUp(window, { code: "AltRight", key: "Alt" });
  await press("Save");
  expect((await settingsOf(api)).shortcut.key).toBe("AltRight");
  expect(where()).toBe("The Alt key to the right of the space bar");
  await waitFor(() => expect(document.activeElement).toBe(field));
  await toTheEnd();
  screen.getByText("Right Alt");
  expect(where()).toBe("The Alt key to the right of the space bar");
});

test("names the key of a Mac as the Mac does", async () => {
  const { api } = app({
    scene: "normal",
    platform: "mac",
    settings: { setup_done: false, shortcut: { modifiers: [], key: "MetaRight" } },
  });
  show(api);
  await button("Use another key");
  expect(where()).toBe("The Command key to the right of the space bar");
  expect(document.querySelector(".setup-keys-name")?.textContent).toBe("⌘");
});

test.each([
  ["windows", ["ctrl", "meta"], "", "hold", "Hold Ctrl and the Windows key", "Ctrl,Win"],
  ["windows", ["ctrl"], "MetaLeft", "hold", "Hold Ctrl and the Windows key", "Ctrl,Win"],
  ["windows", ["meta"], "ControlLeft", "toggle", "Press the Windows key and Ctrl", "Ctrl,Win"],
  ["windows", ["shift"], "AltRight", "hold", "Hold Shift and Alt", "Shift,Alt"],
  ["mac", ["alt"], "Space", "hold", "Hold Option and the space bar", "⌥,"],
  ["windows", [], "ControlLeft", "hold", "The Ctrl key to the left of the space bar", "Ctrl"],
  ["windows", [], "MetaRight", "hold", "The Windows key to the right of the space bar", "Win"],
] as const)(
  "marks %s %s %s on the keyboard",
  async (platform, modifiers, key, press_mode, words, marks) => {
    const { api } = app({
      scene: "normal",
      platform,
      settings: { setup_done: false, press_mode, shortcut: { modifiers: [...modifiers], key } },
    });
    show(api);
    await button("Use another key");
    expect(where()).toBe(words);
    const signs = [...document.querySelectorAll(".setup-keys-name")].map((s) => s.textContent);
    expect(signs.join()).toBe(marks);
    expect(document.querySelectorAll(".setup-keys-slot")).toHaveLength(signs.length);
  },
);

test.each([
  [[], "F9"],
  [["ctrl"], "F9"],
  [["ctrl", "shift"], "Space"],
  [[], "MouseMiddle"],
] as const)("draws no keyboard for %s %s", async (modifiers, key) => {
  const { api } = app({
    scene: "normal",
    settings: { setup_done: false, shortcut: { modifiers: [...modifiers], key } },
  });
  show(api);
  await button("Use another key");
  expect(document.querySelector(".setup-keys")).toBeNull();
  expect(where()).toBeUndefined();
});

test("a failed practice does not keep the person in setup", async () => {
  const { api } = app({
    scene: "engine_crash",
    settings: { setup_done: false, crash_reports: "no", dictation_languages: ["en"] },
  });
  show(api);
  await press("Hold and talk");
  await press("Press again to type");
  await press("Finish");
  await heading("Setup is finished");
});

test("continues where it stopped after the app was closed", async () => {
  const { api } = app();
  const first = show(api);
  await press("Download 32 MB");
  await screen.findByText("Downloaded");
  await press("Continue");
  await press("Continue");
  await heading("Say one sentence");
  first.unmount();
  show(api);
  await heading("Say one sentence");
});

test("every step can be opened again, and the heading takes the focus", async () => {
  const { api } = app({ scene: "normal", settings: { setup_done: false, crash_reports: "yes" } });
  show(api);
  await heading("Say one sentence");
  for (const [name, title] of [
    [/Languages/, "Which languages do you speak?"],
    [/Microphone/, "Let Loosetype hear you"],
  ] as const) {
    await userEvent.click(step(name));
    const shown = await heading(title);
    await waitFor(() => expect(document.activeElement).toBe(shown));
  }
  await press("Back");
  await heading("Which languages do you speak?");
});

test("offers to load again when the app did not answer", async () => {
  const { api } = app();
  const packs = api.packs;
  api.packs = () => Promise.resolve({ status: "error", error: { code: "internal" } });
  show(api);
  await screen.findByText("Setup did not load");
  api.packs = packs;
  await press("Try again");
  await heading("Which languages do you speak?");
});

test("says so when a command did not work", async () => {
  const { api } = app();
  api.changeSetting = () => Promise.resolve({ status: "error", error: { code: "storage_failed" } });
  show(api);
  await press("Download 32 MB");
  await screen.findByText("That did not work.");
});

test.each([...languages, LONG])("has no accessibility faults in %s", async (language) => {
  const { api } = app({ platform: "mac" });
  const view = show(api, language);
  await screen.findByRole("heading", { level: 1 });
  const check = async () =>
    expect((await axe.run(view.container)).violations.map((v) => v.id)).toEqual([]);
  await check();
  const steps = () => view.container.querySelectorAll<HTMLButtonElement>(".k-step");
  for (const index of [1, 2]) {
    await userEvent.click(steps()[index] as HTMLElement);
    await check();
  }
});
