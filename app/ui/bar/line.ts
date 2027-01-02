import type { TFunction } from "i18next";
import type { BarState, CopyReason, Screen } from "../generated/bindings";
import type { MarkKind } from "./marks";

/** What pressing the button on the line does. */
export type LineAction =
  | { kind: "original"; id: string }
  | { kind: "undo"; id: string }
  | { kind: "open"; screen: Screen }
  | { kind: "allow_microphone" }
  | { kind: "download"; language: string };

/**
 * What a line shows: at most five English words and one button. `null` is the small idle block.
 */
export type Line = {
  look: "blue" | "green" | "white";
  /** Changes when the line becomes another one and not only its numbers. */
  shape: string;
  title: string;
  /** What to do next, or one fact that the title needs. */
  more?: string;
  /** Only a screen reader says it. The eye has the letter or the mark. */
  heard?: string;
  mark?: MarkKind;
  language?: string;
  /** One press goes on in this language. */
  next?: { language: string; text: string };
  percent?: number;
  showsPasteKey?: boolean;
  button?: { text: string; action: LineAction };
  small: boolean;
};

/** Why nothing was typed, where that helps. */
const NOT_TYPED: Partial<Record<CopyReason, string>> = {
  window_changed: "window_changed",
  password_field: "in_password_field",
  administrator_window: "administrator_window",
  no_text_field: "no_text_field",
};

export type Context = {
  t: TFunction<"bar">;
  languageName: (tag: string) => string;
  /** What can be switched to. */
  languages: readonly string[];
};

/** The language after this one. With two languages, always the other. */
function after(language: string, languages: readonly string[]): string | undefined {
  if (languages.length === 0) return undefined;
  const next = languages[(languages.indexOf(language) + 1) % languages.length];
  return next === language ? undefined : next;
}

/** `wantsSmall` is true once the person has seen the long lines. */
export function lineFor(state: BarState, wantsSmall: boolean, context: Context): Line | null {
  const { t, languageName } = context;
  const white = (more: Omit<Line, "look" | "small">): Line => ({
    look: "white",
    small: false,
    ...more,
  });
  const blue = (more: Omit<Line, "look" | "small" | "more">, help?: string): Line => ({
    look: "blue",
    small: wantsSmall,
    ...more,
    ...(help && !wantsSmall ? { more: help } : {}),
  });
  switch (state.kind) {
    case "idle":
      return null;
    case "listening": {
      const { language, press_to_stop, hint } = state;
      const line: Omit<Line, "small" | "title"> = {
        look: "blue",
        shape: `listening ${press_to_stop} ${hint?.kind ?? ""}`,
        mark: "listening",
        language,
        heard: languageName(language),
      };
      if (hint?.kind === "no_sound") {
        return {
          ...line,
          small: false,
          title: t("no_sound"),
          more: hint.microphone,
          button: { text: t("choose_microphone"), action: { kind: "open", screen: "settings" } },
        };
      }
      if (hint?.kind === "time_almost_up") {
        return {
          ...line,
          small: false,
          title: t("time_almost_up"),
        };
      }
      const next = after(language, context.languages);
      return blue(
        {
          ...line,
          title: t("listening"),
          ...(next
            ? {
                next: {
                  language: next,
                  text: t("switch_language", { language: languageName(next) }),
                },
              }
            : {}),
        },
        t(press_to_stop ? "press_again" : "let_go"),
      );
    }
    case "working":
      return blue({ shape: "working", mark: "working", title: t("working") });
    case "offline":
      return {
        look: "blue",
        small: false,
        shape: "offline",
        mark: "offline",
        title: t("offline"),
        more: t("offline_help"),
      };
    case "typed":
      return {
        look: "green",
        small: wantsSmall,
        shape: `typed ${state.can_use_original}`,
        title: t("typed"),
        ...(state.can_use_original
          ? {
              button: {
                text: t(wantsSmall ? "original" : "use_original"),
                action: { kind: "original", id: state.id },
              },
            }
          : {}),
      };
    case "copied": {
      const reason = NOT_TYPED[state.reason];
      return white({
        shape: `copied ${state.reason}`,
        mark: "copied",
        title: t(reason ?? "copied"),
        ...(reason ? { heard: t("copied") } : {}),
        more: t("paste_with"),
        showsPasteKey: true,
      });
    }
    case "enter_not_pressed":
      return white({ shape: "enter_not_pressed", mark: "paused", title: t("enter_not_pressed") });
    case "cancelled":
      return white({
        shape: "cancelled",
        mark: "cancelled",
        title: t("cancelled"),
        button: { text: t("undo"), action: { kind: "undo", id: state.id } },
      });
    case "busy":
      return white({ shape: "busy", mark: "busy", title: t("busy") });
    case "no_microphone":
      return white({
        shape: "no_microphone",
        mark: "silent",
        title: t("no_microphone"),
        button: { text: t("choose_microphone"), action: { kind: "open", screen: "settings" } },
      });
    case "language_missing":
      return white({
        shape: "language_missing",
        mark: "missing",
        title: t("language_missing", { language: languageName(state.language) }),
        button: {
          text: t("download"),
          action: { kind: "download", language: state.language },
        },
      });
    case "downloading":
      return white({
        shape: "downloading",
        title: t("downloading", { language: languageName(state.language) }),
        more: t("percent", { percent: state.percent }),
        percent: state.percent,
      });
    case "password_field":
      return white({ shape: "password_field", mark: "paused", title: t("password_field") });
    case "microphone_starting":
      return white({
        shape: "microphone_starting",
        mark: "silent",
        title: t("microphone_starting"),
      });
    case "failed":
      if (state.id) {
        return white({
          shape: "failed",
          mark: "silent",
          title: t("failed"),
          button: { text: t("open_history"), action: { kind: "open", screen: "history" } },
        });
      }
      if (state.code === "no_speech") {
        return white({
          shape: "no_speech",
          mark: "missing",
          title: t("no_speech"),
          more: t("no_speech_help"),
        });
      }
      if (state.code === "microphone_denied") {
        return white({
          shape: "microphone_denied",
          mark: "silent",
          title: t("microphone_denied"),
          button: { text: t("open_settings"), action: { kind: "allow_microphone" } },
        });
      }
      return white({
        shape: "failed",
        mark: "silent",
        title: t("failed_nothing"),
        ...(state.code.startsWith("microphone_")
          ? {
              button: {
                text: t("choose_microphone"),
                action: { kind: "open", screen: "settings" },
              },
            }
          : {}),
      });
  }
}

/** The line as one sentence for a screen reader. */
export function spoken(line: Line | null, pasteKey: string): string {
  if (!line) return "";
  const text = [line.title, line.heard, line.more].filter(Boolean).join(". ");
  return line.showsPasteKey ? `${text} ${pasteKey}` : text;
}
