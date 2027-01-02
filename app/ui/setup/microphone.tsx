import { useTranslation } from "react-i18next";
import { useApi } from "../api";
import { Button, LetterBlock, Select, StatusLine } from "../kit";
import type { Ready, Run } from "./data";
import { grantOf } from "./progress";
import type { View } from "./view";

/** No device: the app picks one. */
const AUTOMATIC = "";

export function useMicrophone(ready: Ready, run: Run, goOn: () => void): View {
  const { t } = useTranslation("setup");
  const api = useApi();
  const { settings, platform, permissions, microphones } = ready;
  const grant = grantOf(permissions, "microphone");
  const isAllowed = grant === "granted";
  const isReady = isAllowed && microphones.length > 0;

  let status = "";
  if (grant === "denied") status = t("mic_denied");
  else if (isAllowed) status = isReady ? t("mic_ready") : t("mic_none");

  let action: { label: string; press: () => void } | undefined;
  if (isReady) action = { label: t("continue"), press: goOn };
  else if (grant === "denied") {
    action = {
      label: t(platform === "mac" ? "open_mac_settings" : "open_settings"),
      press: () => void run(api.openPermissionSettings("microphone")),
    };
  } else if (!isAllowed) {
    action = {
      label: t("allow_microphone"),
      press: () => void run(api.requestPermission("microphone")),
    };
  }

  const chosen = microphones.find(({ id }) => id === settings.microphone)?.id ?? AUTOMATIC;
  return {
    title: t("mic_title"),
    lead: t("mic_lead"),
    body: (
      <>
        <div className="setup-state">
          <StatusLine isError={grant === "denied" || (isAllowed && !isReady)}>{status}</StatusLine>
          {isReady && (
            <Select
              label={t("microphone")}
              value={chosen}
              options={[
                { value: AUTOMATIC, label: t("automatic") },
                ...microphones.map(({ id, name }) => ({ value: id, label: name })),
              ]}
              onChange={(id) => {
                const value = id === AUTOMATIC ? null : id;
                void run(api.changeSetting({ name: "microphone", value }));
              }}
            />
          )}
        </div>
        <div className="setup-actions">
          {action && <Button onPress={action.press}>{action.label}</Button>}
          {(grant === "denied" || (isAllowed && !isReady)) && (
            <Button look="quiet" onPress={goOn}>
              {t("continue")}
            </Button>
          )}
        </div>
      </>
    ),
    art: <LetterBlock letter={t("letter")} isDown={!isReady} />,
  };
}
