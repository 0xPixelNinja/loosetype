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

/** As it is said in words, where Cmd is too short. */
const wholeName = (t: Translate, modifier: Modifier, platform: Platform) =>
  platform === "mac" && modifier === "meta" ? "Command" : modifierName(t, modifier, platform);

function keyName(t: Translate, key: string, platform: Platform) {
  const [, name = "", side = ""] = key.match(/^(Control|Alt|Shift|Meta)(Left|Right)$/) ?? [];
  const modifier = ALONE[name];
  if (modifier) {
    return t(side === "Right" ? "key_right" : "key_left", {
      key: wholeName(t, modifier, platform),
    });
  }
  if (key in MOUSE) return t(MOUSE[key as keyof typeof MOUSE]);
  if (key === "Space") return t("key_space");
  if (key === "CapsLock") return t("key_caps_lock");
  return key.replace(/^(Key|Digit)/, "").replace(/([a-z])([A-Z0-9])/g, "$1 $2");
}

const MOUSE = {
  MouseMiddle: "key_mouse_middle",
  MouseBack: "key_mouse_back",
  MouseForward: "key_mouse_forward",
} as const;

/* The Copilot key of a laptop sends these three together. */
const isCopilot = ({ modifiers, key }: Shortcut) =>
  key === "F23" && modifiers.includes("shift") && modifiers.includes("meta");

/** Names a modifier alone, without the side it is on. */
export function useModifierName() {
  const { t } = useTranslation("kit");
  return (modifier: Modifier, platform: Platform) => wholeName(t, modifier, platform);
}

/** Names a shortcut the way the keys of that system are marked. */
export function useShortcutName() {
  const { t } = useTranslation("kit");
  return (shortcut: Shortcut, platform: Platform) => {
    /* Two modifiers and no key. */
    if (!shortcut.key) {
      return shortcut.modifiers.map((m) => modifierName(t, m, platform)).join(" + ");
    }
    const copilot = isCopilot(shortcut);
    const modifiers = copilot
      ? shortcut.modifiers.filter((modifier) => modifier !== "shift" && modifier !== "meta")
      : shortcut.modifiers;
    return [
      ...modifiers.map((modifier) => modifierName(t, modifier, platform)),
      copilot ? t("key_copilot") : keyName(t, shortcut.key, platform),
    ].join("+");
  };
}

export const pasteShortcut = (platform: Platform): Shortcut => ({
  modifiers: [platform === "mac" ? "meta" : "ctrl"],
  key: "KeyV",
});
