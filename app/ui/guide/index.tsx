import { openWindow } from "../kit/window";
import { Guide } from "./guide";

document.documentElement.classList.add("guide-window");
void openWindow(<Guide />);
