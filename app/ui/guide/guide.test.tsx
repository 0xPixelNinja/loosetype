import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nextProvider } from "react-i18next";
import { beforeEach, expect, test, vi } from "vitest";
import { type Api, ApiProvider } from "../api";
import { createFake } from "../api/fake";
import type { GuideView } from "../generated/bindings";
import { createI18n, languages } from "../i18n";
import { Guide } from "./guide";

beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
});

function open(options: Parameters<typeof createFake>[0] = {}, language = "en") {
  let moved: (view: GuideView) => void = () => {};
  const api: Api = {
    ...createFake({ platform: "mac", ...options }),
    listenGuide(handler) {
      moved = handler;
      return () => {};
    },
  };
  const close = vi.spyOn(api, "closeGuide");
  const size = vi.spyOn(api, "sizeGuide");
  document.documentElement.lang = language;
  render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <Guide />
      </I18nextProvider>
    </ApiProvider>,
  );
  const move = (view: GuideView) => act(() => moved(view));
  return { close, size, move };
}

const pointer = () => document.querySelector(".guide-pointer");

test("says what to do, tells its size and can be closed", async () => {
  const { close, size } = open();
  await screen.findByRole("heading", { name: "Turn on Loosetype" });
  screen.getByText("Then confirm what macOS asks.");
  screen.getByText("System & App Protection Override");
  expect(size).toHaveBeenCalled();
  await userEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(close).toHaveBeenCalled();
});

test("names the page that an older Mac has", async () => {
  open({ olderMac: true });
  await screen.findByText("Accessibility");
});

test("points to where the list is, and nowhere when there is no window", async () => {
  const { move } = open();
  await screen.findByRole("heading");
  expect(pointer()).toBeNull();
  move({ is_split: true, list_side: "left" });
  expect(pointer()).not.toBeNull();
  expect(screen.getByRole("main").dataset.list).toBe("left");
});

test.each(languages)("has no accessibility faults in %s", async (language) => {
  open({ listSide: "left" }, language);
  await screen.findByRole("heading");
  const { violations } = await axe.run(document.body, {
    rules: { "color-contrast": { enabled: false }, region: { enabled: false } },
  });
  expect(violations).toEqual([]);
});
