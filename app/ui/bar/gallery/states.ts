import type { BarState } from "../../generated/bindings";

const id = "fake-000001";
const listening = { kind: "listening", language: "en", press_to_stop: false } as const;

export const states: BarState[] = [
  listening,
  { ...listening, language: "ar", press_to_stop: true },
  { ...listening, hint: { kind: "no_sound", microphone: "USB headset" } },
  { ...listening, hint: { kind: "time_almost_up" } },
  { ...listening, press_to_stop: true, hint: { kind: "help", hint: "still_listening" } },
  { ...listening, press_to_stop: true, hint: { kind: "help", hint: "now_hold" } },
  { kind: "working" },
  { kind: "typed", id, can_use_original: true },
  { kind: "typed", id, can_use_original: false },
  { kind: "enter_not_pressed" },
  { kind: "copied", id, reason: "window_changed" },
  { kind: "copied", id, reason: "no_text_field" },
  { kind: "copied", id, reason: "password_field" },
  { kind: "copied", id, reason: "administrator_window" },
  { kind: "copied", id, reason: "no_access" },
  { kind: "cancelled", id },
  { kind: "busy" },
  { kind: "no_microphone" },
  { kind: "language_missing", language: "ja" },
  { kind: "downloading", language: "ja", percent: 62 },
  { kind: "offline" },
  { kind: "password_field" },
  { kind: "microphone_starting" },
  { kind: "hint", hint: "hold_to_talk" },
  { kind: "hint", hint: "now_press" },
  { kind: "failed", id, code: "engine_crashed" },
  { kind: "failed", id: null, code: "no_speech" },
  { kind: "failed", id: null, code: "microphone_denied" },
];
