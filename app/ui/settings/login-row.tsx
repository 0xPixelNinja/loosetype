import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Switch } from "../kit";
import { Row } from "./row";
import type { GroupProps } from "./save";

export function LoginRow({ settings, info, save, notSaved }: GroupProps) {
  const { t } = useTranslation("settings");
  /* It was turned on here and the system still says no. */
  const [isRefused, setRefused] = useState(false);
  const change = async (value: boolean) => {
    const answer = await save({ name: "start_at_login", value });
    setRefused(value && answer.status === "ok" && !answer.data.start_at_login);
  };
  const problem =
    (notSaved === "start_at_login" && t("not_saved")) ||
    (isRefused && !settings.start_at_login && t(`login_off_${info.platform}`));
  return (
    <Row title={t("login")} problem={problem}>
      <Switch isSelected={settings.start_at_login} onChange={(value) => void change(value)} />
    </Row>
  );
}
