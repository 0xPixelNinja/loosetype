import { type KeyboardEvent, type Ref, useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useLoaded } from "../api";
import { WordDialog } from "../dictionary/word-dialog";
import type { Dictation } from "../generated/bindings";
import { useFormat } from "../i18n";
import { Button, Segments, StatusLine, showMessage, Tooltip } from "../kit";
import { Deck } from "./deck";
import { daysLeft, problemOf, textOf } from "./dictation";
import { Failed } from "./failed";
import { Problem } from "./problem";
import { said } from "./said";
import { usePicked } from "./use-picked";
import { isKnown } from "./words";

export type Mode = "typed" | "said";

/* How long a text is decides how large it is set. */
const SHORT = 110;
const LONG_TEXT = 320;

const loadWords = (api: Api) => api.dictionary();

type DetailsProps = { dictation: Dictation; onRead: () => void; onDelete: () => void };

/** The chosen dictation: its facts, its text and what can be done with it. */
export function Details({ dictation, onRead, onDelete }: DetailsProps) {
  const { t } = useTranslation("history");
  const { data: entries = [] } = useLoaded(loadWords, ["dictionary_changed"]);
  const [mode, setMode] = useState<Mode>("typed");
  const [of, setOf] = useState(dictation.id);
  /* Another one starts as it was typed. The foot stays, so the focus stays on its buttons. */
  if (of !== dictation.id) {
    setOf(dictation.id);
    setMode("typed");
  }
  const text = textOf(dictation);
  const problem = text ? problemOf(dictation) : undefined;
  const language = dictation.language ?? undefined;
  const shown = text && mode === "said" ? (dictation.original ?? text) : (text ?? "");
  const picked = usePicked(`${dictation.id}:${mode}`, shown, language);
  const known = picked.phrase !== undefined && isKnown(picked.phrase, entries, language);
  const [dialog, setDialog] = useState({ heard: "", turn: 0, isOpen: false });
  const add = () =>
    setDialog(({ turn }) => ({ heard: picked.phrase ?? "", turn: turn + 1, isOpen: true }));
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const isEnter = event.key === "Enter" && picked.phrase !== undefined && !known;
    if (isEnter) add();
    if (isEnter || picked.onKey(event)) event.preventDefault();
  };
  return (
    <div className="history-detail">
      <div className="history-view k-scroll">
        {problem && <Problem dictation={dictation} problem={problem} />}
        <Facts dictation={dictation} {...(text ? { mode, onMode: setMode } : {})} />
        {text ? (
          <Text
            dictation={dictation}
            text={text}
            mode={mode}
            ref={picked.ref}
            onKeyDown={onKeyDown}
            onFocus={picked.restore}
            onPress={picked.clear}
          />
        ) : (
          <Failed key={dictation.id} dictation={dictation} />
        )}
      </div>
      <Deck
        dictation={dictation}
        {...(text
          ? {
              version: mode,
              onRead,
              word: {
                isPicked: picked.phrase !== undefined,
                isKnown: known,
                onAdd: add,
                /* The button goes once the word is added, so the dialog returns to the text. */
                onOffer: () => {
                  picked.ref.current?.focus();
                  add();
                },
              },
            }
          : {})}
        onDelete={onDelete}
      />
      <div className="k-hidden">
        <StatusLine>
          {picked.phrase && t(known ? "picked_known" : "picked", { text: picked.phrase })}
        </StatusLine>
      </div>
      <WordDialog
        key={dialog.turn}
        word={undefined}
        heard={dialog.heard}
        isOpen={dialog.isOpen}
        onClose={() => setDialog((old) => ({ ...old, isOpen: false }))}
        onAdded={() => {
          picked.clear();
          showMessage(t("added"));
        }}
      />
    </div>
  );
}

type FactsProps = { dictation: Dictation; mode?: Mode; onMode?: (mode: Mode) => void };

function Facts({ dictation, mode, onMode }: FactsProps) {
  const { t } = useTranslation("history");
  const format = useFormat();
  const left = daysLeft(dictation);
  const leftText = t("days_left", { count: left.days });
  const { started_at, app_name, language } = dictation;
  return (
    <div className="history-facts">
      <Tooltip text={leftText}>
        <Button look="link">
          {t("when", { day: format.day(started_at), time: format.time(started_at) })}
        </Button>
      </Tooltip>
      {app_name && <span dir="auto">{app_name}</span>}
      {mode && language && <span>{format.languageName(language)}</span>}
      {left.isSoon && <b>{leftText}</b>}
      {mode && onMode && (
        <Segments
          label={t("version")}
          options={[
            { value: "typed", label: t("typed") },
            { value: "said", label: t("said") },
          ]}
          value={mode}
          onChange={onMode}
        />
      )}
    </div>
  );
}

type TextProps = {
  dictation: Dictation;
  text: string;
  mode: Mode;
  ref: Ref<HTMLDivElement>;
  onKeyDown: (event: KeyboardEvent<HTMLElement>) => void;
  onFocus: () => void;
  onPress: () => void;
};

/** A text to read and choose words in. It cannot be changed. */
function Text({ dictation, text, mode, ref, onKeyDown, onFocus, onPress }: TextProps) {
  const { t } = useTranslation("history");
  const size = text.length < SHORT ? "short" : text.length > LONG_TEXT ? "long" : "medium";
  const language = dictation.language ?? undefined;
  return (
    // biome-ignore lint/a11y/useSemanticElements: a field would not keep the marks of what was said
    <div
      ref={ref}
      role="textbox"
      aria-label={t("text")}
      aria-readonly="true"
      aria-multiline="true"
      tabIndex={0}
      className={`history-text history-text-${size}`}
      lang={language}
      dir="auto"
      onKeyDown={onKeyDown}
      /* Some browsers drop the selection while a dialog is open. */
      onFocus={onFocus}
      /* A new press starts over, so that the focus does not bring the old words back. */
      onMouseDown={(event) => !event.shiftKey && onPress()}
    >
      {mode === "typed"
        ? text
        : said(dictation.original ?? text, text, language).map((piece, place) =>
            piece.isLeftOut ? (
              // biome-ignore lint/suspicious/noArrayIndexKey: the pieces of one text keep their places
              <span key={place} className="history-left-out">
                {piece.text}
              </span>
            ) : (
              piece.text
            ),
          )}
    </div>
  );
}
