import { useTranslation } from "react-i18next";
import { Switch } from "../kit";
import { Group } from "./group";
import { MicrophoneRow } from "./microphone-row";
import { ModelRow } from "./model-row";
import { Row } from "./row";
import type { GroupProps } from "./save";
import { ShortcutRow } from "./shortcut-row";

export function Dictating(props: GroupProps) {
  const { t } = useTranslation("settings");
  const { settings, save, notSaved } = props;
  return (
    <Group title={t("dictating")}>
      <ShortcutRow {...props} />
      <MicrophoneRow {...props} />
      <Row
        title={t("cleanup")}
        description={t("cleanup_more")}
        problem={notSaved === "cleanup" && t("not_saved")}
      >
        <Switch
          isSelected={settings.cleanup === "light"}
          onChange={(on) => void save({ name: "cleanup", value: on ? "light" : "off" })}
        />
      </Row>
      <Row
        title={t("press_enter")}
        description={t("press_enter_more")}
        problem={notSaved === "press_enter" && t("not_saved")}
      >
        <Switch
          isSelected={settings.press_enter}
          onChange={(on) => void save({ name: "press_enter", value: on })}
        />
      </Row>
      <ModelRow {...props} />
    </Group>
  );
}
