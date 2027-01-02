import { openWindow } from "../../kit/window";
import { Gallery } from "./gallery";

/* For development only: `just ui`, then /guide/gallery.html?list=left&lang=de&mac=older.
   The build never reaches it. */
void openWindow(<Gallery />);
