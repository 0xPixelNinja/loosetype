import { openWindow } from "../window";
import { Gallery } from "./gallery";

/*
 * For development only: `just ui`, then /kit/gallery.html?lang=ar&theme=dark. The build starts from
 * the two windows and never reaches this page.
 */
void openWindow(<Gallery />);
