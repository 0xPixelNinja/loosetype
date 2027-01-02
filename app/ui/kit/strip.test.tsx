import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nProvider } from "react-aria-components/I18nProvider";
import { I18nextProvider } from "react-i18next";
import { expect, test, vi } from "vitest";
import { ApiProvider } from "../api";
import { createFake } from "../api/fake";
import type { FrameView, Platform } from "../generated/bindings";
import { createI18n } from "../i18n";
import { Dialog } from "./dialog";
import { Strip } from "./strip";

const open = (platform: Platform, frame: Partial<FrameView> = {}, language = "en") => {
  const api = createFake({ platform, frame });
  const act = vi.spyOn(api, "actOnWindow");
  const place = vi.spyOn(api, "placeMaximize");
  const view = render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <I18nProvider locale={language}>
          <Strip>
            <main>here</main>
          </Strip>
        </I18nProvider>
      </I18nextProvider>
    </ApiProvider>,
  );
  return { act, place, strip: () => view.container.querySelector(".k-strip"), view };
};

test.each([
  ["en", ["Minimise", "Maximise", "Close"]],
  ["de", ["Minimieren", "Maximieren", "Schließen"]],
  ["ar", ["تصغير", "تكبير", "إغلاق"]],
])("names the window buttons in %s", async (language, names) => {
  const { view } = open("windows", {}, language);
  const buttons = await screen.findAllByRole("button");
  expect(buttons.map((button) => button.getAttribute("aria-label"))).toEqual(names);
  const { violations } = await axe.run(view.container);
  expect(violations.map((v) => v.id)).toEqual([]);
});

test("the buttons act on the window and leave the focus alone", async () => {
  const { act } = open("windows");
  await userEvent.click(await screen.findByRole("button", { name: "Maximise" }));
  await userEvent.click(await screen.findByRole("button", { name: "Restore" }));
  await userEvent.click(screen.getByRole("button", { name: "Minimise" }));
  await userEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(act.mock.calls.map(([action]) => action)).toEqual([
    "maximize",
    "maximize",
    "minimize",
    "close",
  ]);
  expect(document.activeElement).toBe(document.body);
});

test("tells where the maximise button is, and again after a new size", async () => {
  const { place } = open("windows");
  await waitFor(() => expect(place).toHaveBeenCalledOnce());
  fireEvent(window, new Event("resize"));
  expect(place).toHaveBeenCalledTimes(2);
});

test("is dimmed while the window is not in front", async () => {
  const { strip } = open("windows", { is_active: false });
  await screen.findByRole("main");
  expect(strip()?.hasAttribute("data-behind")).toBe(true);
});

test("stays in use while a dialog is open", async () => {
  const { act, view } = open("windows");
  await screen.findByRole("main");
  const shown = createFake();
  render(
    <ApiProvider value={shown}>
      <I18nextProvider i18n={createI18n("en")}>
        <Dialog title="Question" isOpen onClose={() => {}} actions={null}>
          text
        </Dialog>
      </I18nextProvider>
    </ApiProvider>,
  );
  await screen.findByRole("dialog");
  await userEvent.click(screen.getByRole("button", { name: "Minimise" }));
  expect(act).toHaveBeenCalledWith("minimize");
  expect(screen.queryByRole("dialog")).not.toBeNull();
  view.unmount();
});

test("a Mac keeps its own buttons, and has no strip in full screen", async () => {
  const { strip, view } = open("mac");
  await screen.findByRole("main");
  expect(strip()?.hasAttribute("data-tauri-drag-region")).toBe(true);
  expect(screen.queryByRole("button")).toBeNull();
  view.unmount();
  const full = open("mac", { is_fullscreen: true });
  await screen.findByRole("main");
  expect(full.strip()).toBeNull();
});
