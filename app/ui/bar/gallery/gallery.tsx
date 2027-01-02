import "../bar.css";
import "./gallery.css";
import { useTranslation } from "react-i18next";
import { useFormat } from "../../i18n";
import { pasteShortcut, useShortcutName } from "../../kit";
import { lineFor } from "../line";
import { LineView } from "../line-view";
import { states } from "./states";

const ignore = () => {};

/** Every line, long and small, on a light and on a dark window. */
export function BarGallery() {
  const { t } = useTranslation("bar");
  const { languageName } = useFormat();
  const nameOf = useShortcutName();
  const keys = {
    paste: nameOf(pasteShortcut("windows"), "windows"),
    talk: nameOf({ modifiers: ["ctrl", "meta"], key: "" }, "windows"),
  };
  const context = { t, languageName, languages: ["en", "ar"] };
  return (
    <main className="bar-gallery">
      {states.flatMap((state, index) =>
        ["light", "dark"].map((ground) => (
          <div key={`${ground} ${index.toString()}`}>
            {[true, false].map((small) => {
              const line = lineFor(state, small, context);
              if (!line || (small && !line.small)) return null;
              const props = { line, keys, onAction: ignore, onLanguage: ignore };
              return <LineView key={String(small)} {...props} />;
            })}
          </div>
        )),
      )}
    </main>
  );
}
