import type { Notebook } from "../types";

/** Flatten the notebook tree into display order with indentation depth. */
export function flattenNotebooks(
  notebooks: Notebook[]
): { nb: Notebook; depth: number }[] {
  const out: { nb: Notebook; depth: number }[] = [];
  const walk = (parentId: string | null, depth: number) => {
    for (const nb of notebooks.filter((x) => x.parent_id === parentId)) {
      out.push({ nb, depth });
      walk(nb.id, depth + 1);
    }
  };
  walk(null, 0);
  return out;
}

/** "Parent › Child" path of a note's notebook, or null if in inbox. */
export function breadcrumb(
  note: { notebook_id: string | null },
  notebooks: Notebook[]
): string | null {
  const names: string[] = [];
  let cur = notebooks.find((nb) => nb.id === note.notebook_id);
  let guard = 0;
  while (cur && guard < 10) {
    names.unshift(cur.name);
    cur = notebooks.find((nb) => nb.id === cur!.parent_id);
    guard++;
  }
  return names.length ? names.join(" / ") : null;
}
