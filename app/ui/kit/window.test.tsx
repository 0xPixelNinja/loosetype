import { waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { createFake } from "../api/fake";
import { openWindow } from "./window";

test("tells the style sheet which system the window is on", async () => {
  vi.stubGlobal("matchMedia", () => ({
    matches: false,
    addEventListener() {},
    removeEventListener() {},
  }));
  const root = document.createElement("div");
  root.id = "root";
  document.body.append(root);
  await openWindow(<p>here</p>, createFake({ platform: "mac" }));
  expect(document.documentElement.dataset.platform).toBe("mac");
  await waitFor(() => expect(root.textContent).toBe("here"));
});
