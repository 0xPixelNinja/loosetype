import { openWindow } from "../kit/window";
import { Bar } from "./bar";

document.documentElement.classList.add("bar-window");
void openWindow(<Bar />);
