import { useTranslation } from "react-i18next";

export function Dictionary() {
  const { t } = useTranslation("dictionary");
  return <h1>{t("title")}</h1>;
}
