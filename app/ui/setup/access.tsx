import { useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { useApi } from "../api";
import { Button, pasteShortcut, StatusLine, useShortcutName } from "../kit";
import { AppleWarning, OtherWindow } from "./art";
import type { Ready, Run } from "./data";
import { grantOf } from "./progress";
import type { View } from "./view";

export function useAccess(ready: Ready, run: Run, goOn: () => void): View {
  const { t } = useTranslation("setup");
  const api = useApi();
  const nameOf = useShortcutName();
  const [isOpened, setOpened] = useState(false);
  const isGranted = grantOf(ready.permissions, "send_paste") === "granted";
  const key = nameOf(pasteShortcut("mac"), "mac");

  let lead: View["lead"] = (
    <>
      {t("access_lead")}
      <strong>{t("access_honest")}</strong>
    </>
  );
  if (isOpened) {
    lead = <Trans t={t} i18nKey="access_turn_on" components={{ name: <bdi dir="ltr" /> }} />;
  }
  if (isGranted) lead = t("access_granted");

  return {
    title: t("access_title"),
    lead,
    body: (
      <>
        <div className="setup-actions">
          <Button
            onPress={() => {
              if (isGranted) return goOn();
              void run(api.openPermissionSettings("send_paste")).then(setOpened);
            }}
          >
            {isGranted ? t("continue") : t("open_mac_settings")}
          </Button>
          {!isGranted && (
            <Button look="quiet" onPress={goOn}>
              {t("paste_instead", { key })}
            </Button>
          )}
        </div>
        <StatusLine>{isGranted ? t("access_on") : ""}</StatusLine>
      </>
    ),
    art: isOpened && !isGranted ? <AppleWarning /> : <OtherWindow />,
  };
}
