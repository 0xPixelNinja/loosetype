import { useTranslation } from "react-i18next";
import { type Api, useLoaded } from "../api";
import { Switch } from "../kit";
import { Row } from "./row";
import type { GroupProps } from "./save";

const loadBlocked = (api: Api) => api.loginBlocked();

export function LoginRow({ settings, info, save, notSaved }: GroupProps) {
  const { t } = useTranslation("settings");
  const { data: isBlocked } = useLoaded(loadBlocked, ["settings"]);
  const problem =
    (notSaved === "start_at_login" && t("not_saved")) ||
    (isBlocked && !settings.start_at_login && t(`login_off_${info.platform}`));
  return (
    <Row title={t("login")} problem={problem}>
      <Switch
        isSelected={settings.start_at_login}
        onChange={(value) => void save({ name: "start_at_login", value })}
      />
    </Row>
  );
}
