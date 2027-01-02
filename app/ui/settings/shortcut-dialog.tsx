import { useContext, useState } from "react";
import { useTranslation } from "react-i18next";
import type { ErrorCode, Shortcut } from "../generated/bindings";
import {
  Button,
  FormChange,
  FormDialog,
  KeyCap,
  RadioCards,
  Segments,
  StatusLine,
  useShortcutName,
} from "../kit";
import { useRecorder } from "./record";
import type { GroupProps } from "./save";

const same = (a: Shortcut, b: Shortcut) => JSON.stringify(a) === JSON.stringify(b);

export const REASONS: Partial<Record<ErrorCode, "taken" | "unsupported">> = {
  shortcut_taken: "taken",
  shortcut_unsupported: "unsupported",
};

export function ShortcutDialog(props: GroupProps & { onClose: () => void }) {
  const { t } = useTranslation("settings");
  const nameOf = useShortcutName();
  const { settings, info, save, setNotSaved, onClose } = props;
  const [shortcut, setShortcut] = useState(settings.shortcut);
  const [mode, setMode] = useState(settings.press_mode);
  const [error, setError] = useState<string>();
  const choose = (next: Shortcut) => {
    setShortcut(next);
    setError(undefined);
  };

  const submit = async () => {
    if (!same(shortcut, settings.shortcut)) {
      const answer = await save({ name: "shortcut", value: shortcut });
      if (answer.status === "error") {
        /* The dialog says it, so the row does not have to. */
        setNotSaved(undefined);
        return setError(t(REASONS[answer.error.code] ?? "not_saved"));
      }
    }
    if (mode !== settings.press_mode) await save({ name: "press_mode", value: mode });
    onClose();
  };

  return (
    <FormDialog
      title={t("shortcut")}
      isOpen
      onClose={onClose}
      submit={t("save")}
      onSubmit={() => void submit()}
      error={error}
    >
      <Recorder
        name={nameOf(shortcut, info.platform)}
        windows={info.platform === "windows"}
        onRecord={choose}
      />
      <Segments
        label={t("suggested")}
        options={info.suggested_shortcuts.map((suggested) => ({
          value: JSON.stringify(suggested),
          label: nameOf(suggested, info.platform),
        }))}
        value={JSON.stringify(shortcut)}
        onChange={(value) => {
          const next = info.suggested_shortcuts.find((s) => JSON.stringify(s) === value);
          if (next) choose(next);
        }}
      />
      <RadioCards
        label={t("press_how")}
        cards={[
          { value: "hold", title: t("hold") },
          { value: "toggle", title: t("toggle") },
        ]}
        value={mode}
        onChange={setMode}
      />
    </FormDialog>
  );
}

/** The chosen key, and the button that records another. It has to sit inside the form. */
function Recorder(props: {
  name: string;
  windows: boolean;
  onRecord: (shortcut: Shortcut) => void;
}) {
  const { name, windows, onRecord } = props;
  const { t } = useTranslation("settings");
  const noteChange = useContext(FormChange);
  const recorder = useRecorder((shortcut) => {
    onRecord(shortcut);
    noteChange();
  }, windows);
  return (
    <div>
      <div className="s-record">
        <KeyCap>{name}</KeyCap>
        <Button look="quiet" small onPress={recorder.toggle}>
          {recorder.isRecording ? t("recording") : t("record")}
        </Button>
      </div>
      <StatusLine>{recorder.isRecording && t("recording_more")}</StatusLine>
    </div>
  );
}
