/**
 * Parse a cheatsheet snippet. "§" characters mark the placeholder zone:
 * they are stripped from the inserted text, and their span is returned
 * so the editor can preselect it (user types directly over the example).
 */
export interface ParsedSnippet {
  text: string;
  /** offsets in `text` — null when the snippet has no placeholder */
  selStart: number | null;
  selEnd: number | null;
}

export function parseSnippet(raw: string): ParsedSnippet {
  const start = raw.indexOf("§");
  const end = raw.lastIndexOf("§");
  const text = raw.replace(/§/g, "");
  if (start === -1 || end <= start) {
    return { text, selStart: null, selEnd: null };
  }
  // after stripping the first "§", everything after it shifts left by one char
  return { text, selStart: start, selEnd: end - 1 };
}
