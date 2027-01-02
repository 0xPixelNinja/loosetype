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
      <ModelRow {...props} />
    </Group>
  );
}
