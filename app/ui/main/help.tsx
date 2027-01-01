import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import { Button, Dialog } from "../kit";

const loadInfo = (api: Api) => api.appInfo();

/** The quiet menu at the foot, and the dialog it opens. */
export function useHelp(openSetting: (row: string) => void) {
  const { t } = useTranslation("main");
  const api = useApi();
  const version = useLoaded(loadInfo).data?.version;
  const [isAbout, setAbout] = useState(false);
  const close = () => setAbout(false);
  return {
    help: {
      label: t("help"),
      items: [
        { id: "shortcut", label: t("shortcut"), onAction: () => openSetting("shortcut") },
        { id: "microphone", label: t("microphone"), onAction: () => openSetting("microphone") },
        { id: "report", label: t("report"), onAction: () => void api.reportProblem() },
        { id: "about", label: t("about"), onAction: () => setAbout(true) },
      ],
    },
    about: (
      <Dialog
        title={t("about_title")}
        isOpen={isAbout}
        onClose={close}
        actions={<Button onPress={close}>{t("close")}</Button>}
      >
        {version && t("version", { version })}
      </Dialog>
    ),
  };
}
