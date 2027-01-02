import { createContext } from "react";

/** Tells a `FormDialog` about a choice in a control that is no native input. */
export const FormChange = createContext<() => void>(() => {});
