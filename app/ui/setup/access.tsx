import { useEffect, useRef, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import { Button, pasteShortcut, StatusLine, useShortcutName } from "../kit";
import { AppleWarning, OtherWindow } from "./art";
import type { Ready, Run } from "./data";
import { grantOf } from "./progress";
import type { View } from "./view";

/** How long the page says that it worked before setup goes on. */
const NOTICE = 1_500;

const loadGuide = (api: Api) => api.guideView();

export function useAccess(
  ready: Ready,
  run: Run,
  goOn: () => void,
  isHere: boolean,
): View & { isToldOn: boolean } {
  const { t } = useTranslation("setup");
  const api = useApi();
  const nameOf = useShortcutName();
  const isSplit = useLoaded(loadGuide).data?.is_split ?? true;
  const [isOpened, setOpened] = useState(false);
  /* The user's own word, for when macOS does not say. */
  const [isToldOn, setToldOn] = useState(false);
  const grant = grantOf(ready.permissions, "send_paste");
  const isGranted = grant === "granted";
  const key = nameOf(pasteShortcut("mac"), "mac");

  const isWaiting = isHere && isOpened && !isGranted;
  /* It worked while the user watched. Who comes back later is left where they are. */
  const hasArrived = isHere && isOpened && isGranted;
  const latest = useRef({ isHere, goOn });
  useEffect(() => {
    latest.current = { isHere, goOn };
  });
  useEffect(() => {
    if (!isHere) setOpened(false);
  }, [isHere]);
  useEffect(() => {
    if (!isWaiting) return;
    return () => void api.watchAccess(false);
  }, [api, isWaiting]);
  useEffect(() => {
    if (!hasArrived) return;
    const timer = setTimeout(() => latest.current.goOn(), NOTICE);
    return () => clearTimeout(timer);
  }, [hasArrived]);

  const open = async () => {
    const isOpen = await run(api.openPermissionSettings("send_paste"));
    if (!isOpen || !latest.current.isHere) return;
    setOpened(true);
    void api.watchAccess(true);
  };
  const isAsking = isOpened && grant === "unknown";

  let lead: View["lead"] = (
    <>
      {t("access_lead")}
      <strong>{t("access_honest")}</strong>
    </>
  );
  if (isOpened) {
    const turnOn = isSplit ? "access_turn_on" : "access_turn_on_older";
    lead = <Trans t={t} i18nKey={turnOn} components={{ name: <bdi /> }} />;
  }
  if (isGranted) lead = t("access_granted");

  let said = "";
  if (isWaiting && grant === "denied") said = t("access_waiting");
  if (isGranted) said = t("access_on");

  return {
    isToldOn,
    title: t("access_title"),
    lead,
    body: (
      <>
        <div className="setup-actions">
          {isAsking && (
            <Button
              onPress={() => {
                setToldOn(true);
                goOn();
              }}
            >
              {t("access_told")}
            </Button>
          )}
          <Button
            look={isAsking ? "quiet" : "main"}
            onPress={() => {
              if (isGranted) return goOn();
              void open();
            }}
          >
            {isGranted ? t("continue") : t("open_mac_settings")}
          </Button>
          {!isGranted && (
            <Button
              look="quiet"
              onPress={() => {
                setToldOn(false);
                goOn();
              }}
            >
              {t("paste_instead", { key })}
            </Button>
          )}
        </div>
        <StatusLine>{said}</StatusLine>
      </>
    ),
    art: isSplit && isOpened && !isGranted ? <AppleWarning /> : <OtherWindow />,
  };
}
