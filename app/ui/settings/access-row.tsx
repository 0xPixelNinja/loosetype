import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import { Button, pasteShortcut, useShortcutName } from "../kit";
import { Row } from "./row";

const loadPermissions = (api: Api) => api.permissions();

/** Shown on the Mac while the app may not paste by itself. */
export function AccessRow() {
  const { t } = useTranslation("settings");
  const api = useApi();
  const nameOf = useShortcutName();
  const [didFail, setFailed] = useState(false);
  const permissions = useLoaded(loadPermissions, ["permissions_changed"]).data;
  const paste = permissions?.find((p) => p.capability === "send_paste");
  if (!paste || paste.grant.kind === "granted") return null;
  const open = async () => {
    const answer = await api.openPermissionSettings("send_paste");
    setFailed(answer.status === "error");
  };
  return (
    <Row
      title={t("access")}
      description={t("access_more", { key: nameOf(pasteShortcut("mac"), "mac") })}
      problem={didFail && t("access_failed")}
    >
      <Button look="quiet" small onPress={() => void open()}>
        {t("access_grant")}
      </Button>
    </Row>
  );
}
