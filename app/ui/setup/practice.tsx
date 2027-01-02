import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { type Api, ApiProvider, useApi, useAppEvent } from "../api";
import { Bar } from "../bar/bar";
import type { BarState, Screen } from "../generated/bindings";
import { useFormat } from "../i18n";
import {
  Button,
  KeyCap,
  Progress,
  pasteShortcut,
  StatusLine,
  TextField,
  useShortcutName,
} from "../kit";
import { useSave } from "../settings/save";
import { ShortcutDialog } from "../settings/shortcut-dialog";
import type { Ready, Run } from "./data";
import { KeyPlace } from "./keyboard";
import { downloadOf, facts, grantOf } from "./progress";
import type { View } from "./view";

/** How the practice went. A failed one still lets the person finish. */
export type Outcome = "typed" | "copied" | "failed";

const done = () => Promise.resolve({ status: "ok" as const, data: null });

/** What was said on this step, kept while the person looks at other steps. */
export function useOutcome(isOn: boolean) {
  const api = useApi();
  const [outcome, setOutcome] = useState<Outcome>();
  const [text, setText] = useState("");
  const take = (state: BarState) => {
    if (state.kind === "typed" || state.kind === "copied") setOutcome(state.kind);
    if (state.kind === "failed" || state.kind === "no_microphone") {
      setOutcome((before) => before ?? "failed");
    }
    /* The paste has usually filled the field already. It is not overwritten. */
    if (state.kind === "typed") {
      void api.dictation(state.id).then((answer) => {
        if (answer.status !== "ok") return;
        const { cleaned, original } = answer.data;
        setText((before) => before || (cleaned ?? original ?? ""));
      });
    }
  };
  useAppEvent((event) => {
    if (isOn && event.kind === "bar") take(event.state);
  });
  return { outcome, text, setText };
}

type FieldProps = {
  value: string;
  onChange: (value: string) => void;
  openScreen: (screen: Screen) => void;
  /** What to do and what to say. The field takes the focus, so these are read with it. */
  "aria-describedby": string;
};

/** A field on the page, with the bar under it. */
function Paper({ openScreen, ...props }: FieldProps) {
  const { t } = useTranslation("setup");
  const api = useApi();
  const field = useRef<HTMLInputElement>(null);
  const open = useRef(openScreen);
  useEffect(() => {
    open.current = openScreen;
  });
  /* A small window must not jump past what to read. */
  useEffect(() => field.current?.focus({ preventScroll: true }), []);
  /* The bar normally has a window of its own. Here it must not move or resize that one. */
  const inPage = useMemo<Api>(
    () => ({
      ...api,
      placeBar: done,
      dragBar: done,
      openBarMenu: done,
      openScreen: (screen) => {
        open.current(screen);
        return done();
      },
    }),
    [api],
  );
  return (
    <div className="setup-paper">
      <TextField ref={field} label={t("your_text")} placeholder={t("text_appears")} {...props} />
      {/* A press on the bar must leave the cursor in the field. */}
      <div className="setup-dock" onPointerDownCapture={(event) => event.preventDefault()}>
        <ApiProvider value={inPage}>
          <Bar />
        </ApiProvider>
      </div>
    </div>
  );
}

/** Where the key is, and the way to another one. */
function ChosenKey({ settings, platform, info }: Ready) {
  const { t } = useTranslation("setup");
  const saving = useSave();
  const [isOpen, setOpen] = useState(false);
  return (
    <KeyPlace shortcut={settings.shortcut} platform={platform} pressMode={settings.press_mode}>
      {/* A press with the pointer leaves the cursor in the field, ready for the new key. */}
      <div onPointerDownCapture={(event) => event.preventDefault()}>
        <Button look="quiet" small onPress={() => setOpen(true)}>
          {t("other_key")}
        </Button>
      </div>
      {isOpen && (
        <ShortcutDialog
          {...saving}
          settings={settings}
          info={info}
          onClose={() => setOpen(false)}
        />
      )}
    </KeyPlace>
  );
}

type Moves = {
  finish: () => void;
  openScreen: (screen: Screen) => void;
};

export function usePractice(
  ready: Ready,
  run: Run,
  said: ReturnType<typeof useOutcome>,
  { finish, openScreen }: Moves,
): View {
  const { t } = useTranslation("setup");
  const api = useApi();
  const format = useFormat();
  const nameOf = useShortcutName();
  const id = useId();
  const { settings, platform, packs, permissions } = ready;
  const { outcome, text, setText } = said;
  const download = downloadOf(settings.dictation_languages, packs);
  const key = <KeyCap>{nameOf(settings.shortcut, platform)}</KeyCap>;
  const pasteKey = nameOf(pasteShortcut(platform), platform);
  const byHand = platform === "mac" && grantOf(permissions, "send_paste") !== "granted";

  let status = "";
  if (outcome === "copied" && !text) status = t("paste_here", { key: pasteKey });
  else if (outcome === "typed" || outcome === "copied") {
    status = byHand || outcome === "copied" ? t("works_paste", { key: pasteKey }) : t("works");
  }

  let field = (
    <Paper
      value={text}
      onChange={setText}
      openScreen={openScreen}
      aria-describedby={`${id}-how ${id}-sentence`}
    />
  );
  if (download.kind === "running") {
    field = (
      <div className="setup-waiting">
        <Progress
          label={t("download_progress")}
          value={download.percent}
          text={t("ready_soon", { percent: format.percent(download.percent) })}
        />
      </div>
    );
  } else if (download.kind !== "done") {
    field = (
      <div className="setup-why">
        <StatusLine isError>
          {t(download.kind === "stopped" ? "download_stopped" : "locked")}
          {download.kind === "stopped" && download.retrying && ` ${t("goes_on")}`}
        </StatusLine>
        <Button
          onPress={() => {
            if (download.kind !== "stopped") return openScreen("packs");
            for (const id of download.ids) void run(api.downloadPack(id));
          }}
        >
          {download.kind === "stopped" ? t("try_again") : t("languages")}
        </Button>
      </div>
    );
  }

  const hasMicrophone = facts(ready).microphone;
  if (download.kind === "done" && !hasMicrophone) {
    const isAllowed = grantOf(permissions, "microphone") === "granted";
    field = (
      <div className="setup-why">
        <StatusLine isError>{t(isAllowed ? "mic_none" : "mic_denied")}</StatusLine>
        <Button look="quiet" onPress={() => openScreen("settings")}>
          {t("microphone")}
        </Button>
      </div>
    );
  }

  const canFinish = outcome !== undefined || !hasMicrophone;
  return {
    title: t("try_title"),
    lead: (
      <span id={`${id}-how`}>
        <Trans
          t={t}
          i18nKey={settings.press_mode === "hold" ? "try_hold" : "try_press"}
          components={{ key }}
        />
      </span>
    ),
    body: (
      <>
        <ChosenKey {...ready} />
        <p id={`${id}-sentence`} className="setup-quote">
          {t("sentence")}
        </p>
        {field}
        <div className="setup-finish">
          <StatusLine>{status}</StatusLine>
          {canFinish && <Button onPress={finish}>{t("finish")}</Button>}
        </div>
      </>
    ),
  };
}
