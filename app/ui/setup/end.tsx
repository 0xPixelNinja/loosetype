import { Trans, useTranslation } from "react-i18next";
import { useApi } from "../api";
import { Button, KeyCap, LetterBlock, pasteShortcut, useShortcutName } from "../kit";
import { CrashQuestion } from "./crash";
import type { Ready, Run } from "./data";
import { KeyPlace } from "./keyboard";
import { grantOf } from "./progress";
import type { View } from "./view";

export function useEnd({ settings, platform, permissions }: Ready, run: Run): View {
  const { t } = useTranslation("setup");
  const api = useApi();
  const nameOf = useShortcutName();
  const key = <KeyCap>{nameOf(settings.shortcut, platform)}</KeyCap>;
  const byHand = platform === "mac" && grantOf(permissions, "send_paste") !== "granted";
  return {
    title: t("end_title"),
    lead: (
      <>
        <span>
          <Trans
            t={t}
            i18nKey={settings.press_mode === "hold" ? "end_hold" : "end_press"}
            components={{ key }}
          />
          {byHand && ` ${t("then_paste", { key: nameOf(pasteShortcut(platform), platform) })}`}
        </span>
        {settings.start_at_login && <span>{t("starts")}</span>}
      </>
    ),
    body: (
      <>
        <KeyPlace
          shortcut={settings.shortcut}
          platform={platform}
          pressMode={settings.press_mode}
        />
        <div className="setup-actions">
          <Button onPress={() => void run(api.changeSetting({ name: "setup_done", value: true }))}>
            {t("open_app")}
          </Button>
        </div>
        <CrashQuestion answer={settings.crash_reports} run={run} />
      </>
    ),
    art: <LetterBlock letter={t("letter")} />,
  };
}
