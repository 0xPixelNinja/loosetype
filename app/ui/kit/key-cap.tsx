import "./key-cap.css";
import { useTranslation } from "react-i18next";
import type { Modifier, Platform, Shortcut } from "../generated/bindings";

export function KeyCap({ children }: { children: string }) {
  return <kbd className="k-key">{children}</kbd>;
}

const MAC: Record<Modifier, string> = {
  ctrl: "Control",
  alt: "Option",
  shift: "Shift",
  meta: "Cmd",
};

const ALONE: Record<string, Modifier> = {
  Control: "ctrl",
  Alt: "alt",
  Shift: "shift",
  Meta: "meta",
};

type Translate = ReturnType<typeof useTranslation<"kit">>["t"];

function modifierName(t: Translate, modifier: Modifier, platform: Platform) {
  if (modifier === "shift") return t("key_shift");
  if (platform === "mac") return MAC[modifier];
  if (modifier === "ctrl") return t("key_ctrl");
  return modifier === "alt" ? "Alt" : "Win";
}

function keyName(t: Translate, key: string, platform: Platform) {
  const [, name = "", side = ""] = key.match(/^(Control|Alt|Shift|Meta)(Left|Right)$/) ?? [];
  const modifier = ALONE[name];
  if (modifier) {
    const long = platform === "mac" && modifier === "meta";
    return t(side === "Right" ? "key_right" : "key_left", {
      key: long ? "Command" : modifierName(t, modifier, platform),
    });
  }
  if (key === "Space") return t("key_space");
  if (key === "CapsLock") return t("key_caps_lock");
  return key.replace(/^(Key|Digit)/, "").replace(/([a-z])([A-Z0-9])/g, "$1 $2");
}

/** Names a shortcut the way the keys of that system are marked. */
export function useShortcutName() {
  const { t } = useTranslation("kit");
  return (shortcut: Shortcut, platform: Platform) =>
    [
      ...shortcut.modifiers.map((modifier) => modifierName(t, modifier, platform)),
      keyName(t, shortcut.key, platform),
    ].join("+");
}

export const pasteShortcut = (platform: Platform): Shortcut => ({
  modifiers: [platform === "mac" ? "meta" : "ctrl"],
  key: "KeyV",
});
