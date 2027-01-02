import "./settings.css";
import { useTranslation } from "react-i18next";
import { type Api, useLoaded } from "../api";
import { Button, EmptyState, Page, PageHeader } from "../kit";
import { AppGroup } from "./app-group";
import { Dictating } from "./dictating";
import { Footer } from "./footer";
import { Privacy } from "./privacy";
import { useSave } from "./save";

const loadSettings = (api: Api) => api.settings();
const loadInfo = (api: Api) => api.appInfo();

export function Settings() {
  const { t } = useTranslation("settings");
  const settings = useLoaded(loadSettings, ["settings"]);
  const info = useLoaded(loadInfo);
  const saving = useSave();
  const failed = settings.error ?? info.error;
  const group = settings.data &&
    info.data && { ...saving, settings: settings.data, info: info.data };
  return (
    <Page>
      <div className="s-page">
        <PageHeader title={t("title")} />
        {failed && (
          <EmptyState
            isError
            title={t("load_failed")}
            action={
              <Button
                onPress={() => {
                  void settings.reload();
                  void info.reload();
                }}
              >
                {t("try_again")}
              </Button>
            }
          />
        )}
        {group && (
          <>
            <Dictating {...group} />
            <Privacy {...group} />
            <AppGroup {...group} />
            <Footer version={group.info.version} />
          </>
        )}
      </div>
    </Page>
  );
}
