import { openWindow } from "../../kit/window";
import { BarGallery } from "./gallery";

/* For development only: `just ui`, then /bar/gallery.html?lang=ar. The build never reaches it. */
void openWindow(<BarGallery />);
