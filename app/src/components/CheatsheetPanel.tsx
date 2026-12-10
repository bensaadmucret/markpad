export interface Snippet {
  label: string;
  syntax: string;
  insert: string;
  block?: boolean;
}

const SECTIONS: { title: string; items: Snippet[] }[] = [
  {
    title: "Titres",
    items: [
      { label: "Titre 1", syntax: "# Titre", insert: "# §Titre§", block: true },
      { label: "Titre 2", syntax: "## Titre", insert: "## §Titre§", block: true },
      { label: "Titre 3", syntax: "### Titre", insert: "### §Titre§", block: true },
    ],
  },
  {
    title: "Emphase",
    items: [
      { label: "Gras", syntax: "**gras**", insert: "**§gras§**" },
      { label: "Italique", syntax: "*italique*", insert: "*§italique§*" },
      { label: "Barré", syntax: "~~barré~~", insert: "~~§barré§~~" },
      { label: "Code inline", syntax: "`code`", insert: "`§code§`" },
    ],
  },
  {
    title: "Listes",
    items: [
      { label: "Liste à puces", syntax: "- élément", insert: "- §élément§", block: true },
      { label: "Liste numérotée", syntax: "1. élément", insert: "1. §élément§", block: true },
      { label: "Tâche à faire", syntax: "- [ ] tâche", insert: "- [ ] §tâche§", block: true },
      { label: "Tâche cochée", syntax: "- [x] tâche", insert: "- [x] §tâche§", block: true },
    ],
  },
  {
    title: "Code",
    items: [
      {
        label: "Bloc de code",
        syntax: "```lang … ```",
        insert: "```§python§\n\n```",
        block: true,
      },
    ],
  },
  {
    title: "Liens & images",
    items: [
      { label: "Lien", syntax: "[texte](url)", insert: "[§texte§](https://)" },
      { label: "Image", syntax: "![alt](url)", insert: "![§description§](https://)" },
    ],
  },
  {
    title: "Divers",
    items: [
      { label: "Citation", syntax: "> citation", insert: "> §citation§", block: true },
      { label: "Ligne horizontale", syntax: "---", insert: "\n---\n", block: true },
      {
        label: "Tableau",
        syntax: "| col | col |",
        insert: "| §Colonne 1§ | Colonne 2 |\n|---|---|\n| | |",
        block: true,
      },
    ],
  },
];

export default function CheatsheetPanel({
  canInsert,
  onInsert,
  onClose,
}: {
  canInsert: boolean;
  onInsert: (snippet: Snippet) => void;
  onClose: () => void;
}) {
  return (
    <div className="cheatsheet-panel">
      <div className="cheatsheet-header">
        <h3>Aide Markdown</h3>
        <button className="btn btn-ghost icon-only" onClick={onClose} title="Fermer">
          ✕
        </button>
      </div>
      <div className="cheatsheet-body">
        <div className="cheatsheet-hint">
          {canInsert
            ? "Clique un élément pour l'insérer au curseur — le texte d'exemple est présélectionné, tape directement par-dessus."
            : "Ouvre une note pour insérer la syntaxe d'un clic — ou utilise ce panneau comme référence."}
        </div>
        {SECTIONS.map((section) => (
          <div key={section.title} className="cheatsheet-section">
            <div className="cheatsheet-section-title">{section.title}</div>
            {section.items.map((item) => (
              <button
                key={item.label}
                className="cheatsheet-item"
                disabled={!canInsert}
                onClick={() => onInsert(item)}
                title={canInsert ? "Insérer dans la note" : item.syntax}
              >
                <code className="cheatsheet-syntax">{item.syntax}</code>
                <span className="cheatsheet-label">{item.label}</span>
              </button>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}
