import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nextProvider } from "react-i18next";
import { expect, test } from "vitest";
import { ApiProvider } from "../api";
import { createFake } from "../api/fake";
import type { Settings } from "../generated/bindings";
import { createI18n, LONG, languages } from "../i18n";
import { Main } from "./main";

function open(language: string, setup_done = true, settings: Partial<Settings> = {}) {
  const api = createFake({ pace: 0, settings: { setup_done, ...settings } });
  const view = render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <Main />
      </I18nextProvider>
    </ApiProvider>,
  );
  return { api, view };
}

test.each([...languages, LONG])("opens without accessibility faults in %s", async (language) => {
  const { view } = open(language);
  await screen.findByRole("main");
  const { violations } = await axe.run(view.container);
  expect(violations.map((v) => v.id)).toEqual([]);
});

test("moves between screens with the keyboard and by event", async () => {
  const { api } = open("en");
  await screen.findByRole("heading", { name: "History" });
  await userEvent.tab();
  await userEvent.tab();
  await userEvent.keyboard("{Enter}");
  await screen.findByRole("heading", { name: "Dictionary" });
  await api.openScreen("settings");
  await screen.findByRole("heading", { name: "Settings" });
});

test("shows setup until it is done", async () => {
  const { api } = open("en", false);
  await screen.findByRole("heading", { name: "Setup" });
  await api.changeSetting({ name: "setup_done", value: true });
  await screen.findByRole("heading", { name: "History" });
});

test("the menu names the key, as it is pressed", async () => {
  const { api } = open("en");
  await screen.findByText("Ready");
  expect(screen.getByRole("banner").textContent).toContain("Hold and talk: Right Ctrl");
  await api.changeSetting({ name: "press_mode", value: "toggle" });
  await waitFor(() =>
    expect(screen.getByRole("banner").textContent).toContain(
      "Press Right Ctrl. Press again to type",
    ),
  );
});

test("without a language the menu says so and leads to it", async () => {
  open("en", true, { dictation_languages: ["ja"] });
  await screen.findByText("Not ready");
  await userEvent.click(screen.getByRole("button", { name: "Add a language" }));
  await screen.findByRole("heading", { name: "Languages" });
});
