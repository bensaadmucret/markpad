import { describe, it, expect } from "vitest";
import { flattenNotebooks, breadcrumb } from "../notebooks";
import { taskProgress } from "../tasks";
import { parseSnippet } from "../snippets";
import type { Notebook } from "../../types";

const nb = (id: string, name: string, parent_id: string | null = null): Notebook => ({
  id,
  name,
  parent_id,
  updated_at: 0,
  deleted: false,
  note_count: 0,
});

describe("flattenNotebooks", () => {
  it("met les racines en premier, enfants indentés après leur parent", () => {
    const tree = [
      nb("a", "Projets"),
      nb("b", "Personnel"),
      nb("a1", "Markpad", "a"),
      nb("a2", "Client X", "a"),
      nb("a1i", "Sous-sous", "a1"),
    ];
    const flat = flattenNotebooks(tree);
    expect(flat.map((f) => f.nb.name)).toEqual([
      "Projets", "Markpad", "Sous-sous", "Client X", "Personnel",
    ]);
    expect(flat.map((f) => f.depth)).toEqual([0, 1, 2, 1, 0]);
  });

  it("gère une liste vide", () => {
    expect(flattenNotebooks([])).toEqual([]);
  });

  it("un enfant orphelin (parent absent) n'apparaît pas en racine mais ne plante pas", () => {
    const flat = flattenNotebooks([nb("x", "Orphelin", "inexistant")]);
    expect(flat).toEqual([]);
  });
});

describe("breadcrumb", () => {
  const tree = [nb("a", "Projets"), nb("b", "Markpad", "a")];
  it("construit le chemin parent / enfant", () => {
    expect(breadcrumb({ notebook_id: "b" }, tree)).toBe("Projets / Markpad");
  });
  it("notebook racine seul", () => {
    expect(breadcrumb({ notebook_id: "a" }, tree)).toBe("Projets");
  });
  it("null quand la note est dans l'inbox", () => {
    expect(breadcrumb({ notebook_id: null }, tree)).toBeNull();
  });
  it("ne boucle pas sur une référence circulaire", () => {
    const loop = [
      { ...nb("x", "X"), parent_id: "y" },
      { ...nb("y", "Y"), parent_id: "x" },
    ];
    expect(() => breadcrumb({ notebook_id: "x" }, loop)).not.toThrow();
  });
});

describe("taskProgress", () => {
  it("compte les tâches cochées et totales", () => {
    const content = "# Titre\n- [ ] faire A\n- [x] fait B\n- [X] fait C\ndu texte";
    expect(taskProgress(content)).toEqual({ done: 2, total: 3 });
  });
  it("accepte les tâches indentées (sous-listes)", () => {
    expect(taskProgress("- item\n  - [ ] sous-tâche").total).toBe(1);
  });
  it("ignore les cases qui ne sont pas en début d'item de liste", () => {
    expect(taskProgress("du texte - [ ] pas une tâche en ligne")).toEqual({ done: 0, total: 0 });
  });
  it("zéro tâche → total 0", () => {
    expect(taskProgress("# juste un titre")).toEqual({ done: 0, total: 0 });
  });
  it("accepte la puce * en plus de -", () => {
    expect(taskProgress("* [x] fait").done).toBe(1);
  });
});

describe("parseSnippet", () => {
  it("extrait le placeholder entre § et calcule la sélection", () => {
    const r = parseSnippet("**§gras§**");
    expect(r.text).toBe("**gras**");
    // "gras" occupe les positions 2..6 dans le texte final
    expect(r.text.slice(r.selStart!, r.selEnd!)).toBe("gras");
  });
  it("snippet multi-lignes (bloc de code)", () => {
    const r = parseSnippet("```§python§\n\n```");
    expect(r.text).toBe("```python\n\n```");
    expect(r.text.slice(r.selStart!, r.selEnd!)).toBe("python");
  });
  it("sans placeholder → pas de sélection", () => {
    const r = parseSnippet("\n---\n");
    expect(r.text).toBe("\n---\n");
    expect(r.selStart).toBeNull();
  });
  it("un seul § n'est pas un placeholder valide", () => {
    const r = parseSnippet("abc§def");
    expect(r.selStart).toBeNull();
  });
});
