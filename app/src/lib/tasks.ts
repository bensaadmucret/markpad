/** Count markdown task checkboxes in note content: `- [ ]` open, `- [x]` done. */
export function taskProgress(content: string): { done: number; total: number } {
  let done = 0;
  let total = 0;
  for (const line of content.split("\n")) {
    const m = line.match(/^\s*[-*]\s+\[( |x|X)\]/);
    if (m) {
      total++;
      if (m[1].toLowerCase() === "x") done++;
    }
  }
  return { done, total };
}
