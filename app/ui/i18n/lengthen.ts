/** Makes each text about 40% longer and keeps `{{names}}` as they are. */
export function lengthen(texts: Record<string, string>): Record<string, string> {
  return Object.fromEntries(
    Object.entries(texts).map(([key, text]) => {
      const spoken = text.replace(/\{\{.*?\}\}/g, "");
      const extra = "é".repeat(Math.ceil(spoken.length * 0.4));
      return [key, `[${text} ${extra}]`];
    }),
  );
}
