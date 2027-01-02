import type { ReactNode } from "react";
import { Trans, useTranslation } from "react-i18next";
import type { Modifier, Platform, PressMode, Shortcut } from "../generated/bindings";
import { useModifierName } from "../kit";

const SIDED = /^(Control|Alt|Shift|Meta)(Left|Right)$/;
const NAMES: Record<string, Modifier> = {
  Control: "ctrl",
  Alt: "alt",
  Shift: "shift",
  Meta: "meta",
};
const LEFT: Record<Modifier, string> = {
  ctrl: "ControlLeft",
  alt: "AltLeft",
  shift: "ShiftLeft",
  meta: "MetaLeft",
};

/* The signs a Mac keyboard prints on its keys. */
const SIGNS: Record<Modifier, string> = { ctrl: "⌃", alt: "⌥", shift: "⇧", meta: "⌘" };

const SPACE = "Space";

const modifierOf = (code: string) => NAMES[code.match(SIDED)?.[1] ?? ""];

/**
 * The keys to mark, as `KeyboardEvent.code` values: one or two modifiers, or one with the space bar.
 * Nothing for a shortcut that is not found by looking at these two rows.
 */
export function markedKeys({ modifiers, key }: Shortcut, platform: Platform) {
  /* Two modifiers held together have no key of their own. */
  if (key === "") return modifiers.length === 2 ? modifiers.map((name) => LEFT[name]) : undefined;
  const isModifier = modifierOf(key) !== undefined || (key === "Fn" && platform === "mac");
  if (!isModifier && !(key === SPACE && modifiers.length === 1)) return undefined;
  /* A modifier beside the key has no side. The left one is the usual one. */
  const beside = modifiers.filter((name) => name !== modifierOf(key)).map((name) => LEFT[name]);
  return beside.length < 2 ? [...beside, key] : undefined;
}

/* A row up to the arrows: the code of a key, and its width. */
type Keys = readonly (readonly [string, number])[];

function bottomRow(platform: Platform, marked: readonly string[]): Keys {
  if (platform !== "mac") {
    return [
      ["ControlLeft", 30],
      ["MetaLeft", 30],
      ["AltLeft", 30],
      [SPACE, 104],
      ["AltRight", 30],
      ["MetaRight", 30],
      ["ContextMenu", 30],
      ["ControlRight", 30],
    ];
  }
  const keys: Keys = [
    ["Fn", 28],
    ["ControlLeft", 28],
    ["AltLeft", 30],
    ["MetaLeft", 36],
    [SPACE, 104],
    ["MetaRight", 36],
    ["AltRight", 30],
  ];
  /* Only a full-size Mac keyboard has a second Control. */
  return marked.includes("ControlRight") ? [...keys, ["ControlRight", 28]] : keys;
}

const GAP = 4;
const ARROW = 17;

function place(row: Keys, y: number) {
  let end = 2;
  return row.map(([code, width]) => {
    const key = { code, width, x: end, y };
    end += width + GAP;
    return key;
  });
}

type DrawingProps = At & {
  marked: readonly string[];
  /** What is printed on a marked key. */
  sign: (code: string) => string;
};

function Drawing({ marked, platform, sign }: DrawingProps) {
  /* Shift is a row higher, which is drawn only when it is needed. */
  const hasShift = marked.some((code) => modifierOf(code) === "shift");
  const top = hasShift ? 52 : 22;
  const bottom = place(bottomRow(platform, marked), top);
  const last = bottom[bottom.length - 1];
  const end = last ? last.x + last.width : 0;
  const arrows = end + 10;
  const shifts: Keys = [
    ["ShiftLeft", 68],
    ...Array.from({ length: 7 }, (_, key) => [`Letter${key}`, (end - 2 - 136 - 32) / 7] as const),
    ["ShiftRight", 68],
  ];
  const keys = [...(hasShift ? place(shifts, 22) : []), ...bottom];
  return (
    <svg
      className="setup-keys"
      viewBox={`0 0 ${arrows + 3 * ARROW + 2 * GAP + 2} ${top + 32}`}
      direction="ltr"
      aria-hidden="true"
    >
      {keys.map(({ code, width, x, y }) => (
        <path
          key={code}
          className={marked.includes(code) ? "setup-keys-slot" : "setup-keys-cap"}
          d={`M${x} ${y}h${width}v28h-${width}z`}
        />
      ))}
      {/* Left, down and right, with up on top of down. */}
      {[
        [0, 15],
        [1, 15],
        [2, 15],
        [1, 0],
      ].map(([column = 0, y = 0]) => (
        <path
          key={`${column}-${y}`}
          className="setup-keys-cap"
          d={`M${arrows + column * (ARROW + GAP)} ${top + y}h${ARROW}v13h-${ARROW}z`}
        />
      ))}
      {/* A marked key has come loose from its place, as the blocks here do. */}
      {keys
        .filter(({ code }) => marked.includes(code))
        .map(({ code, width, x, y }) => (
          <g key={code} transform={`rotate(-7 ${x + width / 2} ${y - 3})`}>
            <path className="setup-keys-block" d={`M${x} ${y - 18}h${width}v30h-${width}z`} />
            <text className="setup-keys-name" x={x + width / 2} y={y + 2} textAnchor="middle">
              {sign(code)}
            </text>
          </g>
        ))}
    </svg>
  );
}

type At = { platform: Platform };

type Props = At & {
  shortcut: Shortcut;
  pressMode: PressMode;
  /** What can be done about the key, under the words. */
  children?: ReactNode;
};

/** Where the keys are, for modifiers, which are easy to take for something else. */
export function KeyPlace({ shortcut, platform, pressMode, children }: Props) {
  const { t } = useTranslation("setup");
  const nameOf = useModifierName();
  const marked = markedKeys(shortcut, platform);
  if (!marked && !children) return null;

  const name = (code: string) => {
    const modifier = modifierOf(code);
    return modifier ? nameOf(modifier, platform) : code;
  };
  /* As a sentence says it: the Windows key and the space bar are not names alone. */
  const called = (code: string) => {
    if (code === SPACE) return t("space_bar");
    if (modifierOf(code) === "meta" && platform !== "mac") return t("windows_key");
    return name(code);
  };

  let words: ReactNode;
  const [first, second] = marked ?? [];
  if (first && second) {
    words = t(pressMode === "hold" ? "key_hold_two" : "key_press_two", {
      first: called(first),
      second: called(second),
    });
  } else if (first) {
    const isWindows = modifierOf(first) === "meta" && platform !== "mac";
    words = (
      <Trans
        t={t}
        i18nKey={first.endsWith("Right") ? "key_where" : "key_where_left"}
        values={{ key: isWindows ? "Windows" : name(first) }}
        components={{ name: <bdi /> }}
      />
    );
  }

  const sign = (code: string) => {
    const modifier = modifierOf(code);
    if (!modifier) return code === "Fn" ? "fn" : "";
    return platform === "mac" ? SIGNS[modifier] : name(code);
  };

  return (
    <div className="setup-key">
      {marked && <Drawing marked={marked} platform={platform} sign={sign} />}
      <div className="setup-key-words">
        {words && <p>{words}</p>}
        {children}
      </div>
    </div>
  );
}
