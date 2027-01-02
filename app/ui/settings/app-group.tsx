import { useTranslation } from "react-i18next";
import { languages, ownName } from "../i18n";
import { Segments, Select, Switch } from "../kit";
import { AccessRow } from "./access-row";
import { BarRow } from "./bar-row";
import { Group } from "./group";
import { LoginRow } from "./login-row";
import { Row } from "./row";
import type { GroupProps } from "./save";

const SYSTEM = "system";

export function AppGroup(props: GroupProps) {
  const { t } = useTranslation("settings");
  const { settings, info, save, notSaved } = props;
  return (
    <Group title={t("app")}>
      <LoginRow {...props} />
      <Row
        title={t("sounds")}
        description={t("sounds_more")}
        problem={notSaved === "sounds" && t("not_saved")}
      >
        <Switch
          isSelected={settings.sounds}
          onChange={(value) => void save({ name: "sounds", value })}
        />
      </Row>
      <Row
        title={t("updates")}
        description={t("updates_more")}
        problem={notSaved === "auto_update" && t("not_saved")}
      >
        <Switch
          isSelected={settings.auto_update}
          onChange={(value) => void save({ name: "auto_update", value })}
        />
      </Row>
      <Row title={t("language")} problem={notSaved === "interface_language" && t("not_saved")}>
        <Select
          options={[
            { value: SYSTEM, label: t("as_system") },
            ...languages.map((tag) => ({ value: tag, label: ownName(tag), lang: tag })),
          ]}
          value={settings.interface_language ?? SYSTEM}
          onChange={(value) =>
            void save({ name: "interface_language", value: value === SYSTEM ? null : value })
          }
        />
      </Row>
      <Row title={t("appearance")} problem={notSaved === "theme" && t("not_saved")}>
        <Segments
          options={[
            { value: "system", label: t("theme_system") },
            { value: "light", label: t("theme_light") },
            { value: "dark", label: t("theme_dark") },
          ]}
          value={settings.theme}
          onChange={(value) => void save({ name: "theme", value })}
        />
      </Row>
      <BarRow {...props} />
      {info.platform === "mac" && <AccessRow />}
    </Group>
  );
}
