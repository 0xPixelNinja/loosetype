import { convertFileSrc, isTauri } from "@tauri-apps/api/core";
import {
  type AppEvent,
  commands,
  events,
  type FrameView,
  type GuideView,
} from "../generated/bindings";
import { fakeFromAddress } from "./fake";

export * from "./hooks";

/** Everything a screen may ask of the app. Screens use this and never Tauri itself. */
export type Api = typeof commands & {
  /** Returns a function that stops listening. */
  listen: (handler: (event: AppEvent) => void) => () => void;
  recordingUrl: (id: string) => string;
  /** Hears of the guide beside System Settings when it moves. Returns the same as `listen`. */
  listenGuide: (handler: (view: GuideView) => void) => () => void;
  /** Hears of the main window itself. Returns the same as `listen`. */
  listenFrame: (handler: (view: FrameView) => void) => () => void;
};

const real: Api = {
  ...commands,
  listen(handler) {
    const stop = events.appNotice.listen(({ payload }) => handler(payload));
    return () => void stop.then((unlisten) => unlisten());
  },
  recordingUrl: (id) => convertFileSrc(id, "recording"),
  listenGuide(handler) {
    const stop = events.guideNotice.listen(({ payload }) => handler(payload));
    return () => void stop.then((unlisten) => unlisten());
  },
  listenFrame(handler) {
    const stop = events.frameNotice.listen(({ payload }) => handler(payload));
    return () => void stop.then((unlisten) => unlisten());
  },
};

/** In a plain browser, where there is no app, the fake answers. */
export function connect(): Api {
  return isTauri() ? real : fakeFromAddress(location.search);
}
