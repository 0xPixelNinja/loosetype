import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, KeyCap, useShortcutName } from "../kit";
import { Row } from "./row";
import type { GroupProps } from "./save";
import { ShortcutDialog } from "./shortcut-dialog";

export function ShortcutRow(props: GroupProps) {
  const { t } = useTranslation("settings");
  const nameOf = useShortcutName();
  const [isOpen, setOpen] = useState(false);
  const { settings, info, notSaved } = props;
  return (
    <>
      <Row
        name="shortcut"
        title={t("shortcut")}
        problem={notSaved === "press_mode" && t("not_saved")}
      >
        <div className="s-control">
          <KeyCap>{nameOf(settings.shortcut, info.platform)}</KeyCap>
          <Button
            look="quiet"
            small
            aria-label={t("change_of", { name: t("shortcut") })}
            onPress={() => setOpen(true)}
          >
            {t("change")}
          </Button>
        </div>
      </Row>
      {isOpen && <ShortcutDialog {...props} onClose={() => setOpen(false)} />}
    </>
  );
}
