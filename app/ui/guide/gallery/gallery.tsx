import "./gallery.css";
import { useTranslation } from "react-i18next";
import { Guide } from "../guide";

const APPS = ["Terminal", "Loosetype", "Remote Desktop"];

/** The guide beside a drawn stand-in for the window of System Settings. */
export function Gallery() {
  const { t } = useTranslation("guide");
  const query = new URLSearchParams(location.search);
  const side = query.get("list") ?? "nowhere";
  return (
    <main className="stand-in-screen" data-list={side}>
      {side !== "nowhere" && (
        <div className="stand-in">
          <ul className="stand-in-sidebar">
            {[1, 2, 3, 4, 5, 6, 7].map((line) => (
              <li key={line} />
            ))}
          </ul>
          <section>
            <h2>{t(query.get("mac") === "older" ? "page_older" : "page")}</h2>
            <ul>
              {APPS.map((name) => (
                <li key={name}>
                  <span className="stand-in-icon" />
                  <bdi>{name}</bdi>
                  <span className="stand-in-switch" data-on={name === "Terminal" || undefined} />
                </li>
              ))}
            </ul>
            <span className="stand-in-add">+ −</span>
          </section>
        </div>
      )}
      <Guide />
    </main>
  );
}
