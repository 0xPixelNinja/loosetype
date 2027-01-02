import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useLoaded } from "../api";
import { Button, KeyCap, useShortcutName } from "../kit";
import { isWatched } from "./record";
import { Row } from "./row";
import type { GroupProps } from "./save";
import { REASONS, ShortcutDialog } from "./shortcut-dialog";

const loadProblem = (api: Api) => api.shortcutProblem();
const loadPermissions = (api: Api) => api.permissions();

export function ShortcutRow(props: GroupProps) {
  const { t } = useTranslation("settings");
  const nameOf = useShortcutName();
  const [isOpen, setOpen] = useState(false);
  const { settings, info, notSaved } = props;
  const broken = useLoaded(loadProblem, ["settings"]).data;
  const permissions = useLoaded(loadPermissions, ["permissions_changed"]).data;
  /* Access taken away while the app runs, which no binding reports. */
  const refused =
    info.platform === "mac" &&
    isWatched(settings.shortcut) &&
    permissions?.some((p) => p.capability === "send_paste" && p.grant.kind !== "granted");
  const problem =
    (notSaved === "press_mode" && t("not_saved")) ||
    (refused && t("needs_access")) ||
    (broken && t(REASONS[broken] ?? "shortcut_fails"));
  const value = nameOf(settings.shortcut, info.platform);
  return (
    <>
      <Row name="shortcut" title={t("shortcut")} problem={problem}>
        <div className="s-control">
          <KeyCap>{value}</KeyCap>
          <Button
            look="quiet"
            small
            aria-label={t("change_of", { name: t("shortcut"), value })}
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
