import type { Note, Notebook } from "../types";

interface Props {
  notes: Note[];
  notebooks: Notebook[];
  selectedId: string | null;
  title: string;
  trashed: boolean;
  searchQuery: string;
  onSelect: (id: string) => void;
  onCreate: () => void;
  onSearch: (q: string) => void;
}

function relativeTime(ms: number): string {
  const diff = Date.now() - ms;
  const min = Math.floor(diff / 60000);
  if (min < 1) return "à l'instant";
  if (min < 60) return `il y a ${min} min`;
  const h = Math.floor(min / 60);
  if (h < 24) {
    return new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  }
  const d = Math.floor(h / 24);
  if (d === 1) return "hier";
  if (d < 7) return `il y a ${d} jours`;
  if (d < 30) return `il y a ${Math.floor(d / 7)} sem.`;
  return new Date(ms).toLocaleDateString();
}

function snippet(content: string): string {
  return content
    .replace(/^#+\s/gm, "")
    .replace(/[*`>]/g, "")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 100);
}

// task list progress: "- [ ]" / "- [x]" items
function taskProgress(content: string): { done: number; total: number } | null {
  const total = (content.match(/^- \[[ xX]\]/gm) || []).length;
  if (total === 0) return null;
  const done = (content.match(/^- \[[xX]\]/gm) || []).length;
  return { done, total };
}

function breadcrumb(note: Note, notebooks: Notebook[]): string | null {
  const names: string[] = [];
  let cur = notebooks.find((nb) => nb.id === note.notebook_id);
  let guard = 0;
  while (cur && guard < 10) {
    names.unshift(cur.name);
    cur = notebooks.find((nb) => nb.id === cur?.parent_id);
    guard++;
  }
  return names.length ? names.join(" / ") : null;
}

export default function NoteList(props: Props) {
  return (
    <div className="note-list">
      <div className="note-list-header">
        <div className="note-list-title-row">
          <span className="note-list-title">{props.title}</span>
        </div>
        <input
          className="input search-input"
          placeholder="🔍  Filtrer les notes…"
          value={props.searchQuery}
          onChange={(e) => props.onSearch(e.target.value)}
        />
        <button className="btn btn-primary new-note-btn" onClick={props.onCreate}>
          + Nouvelle note
        </button>
      </div>
      <div className="note-list-items">
        {props.notes.map((note) => {
          const crumb = breadcrumb(note, props.notebooks);
          const progress = taskProgress(note.content);
          const text = snippet(note.content);
          return (
            <div
              key={note.id}
              className={`note-card ${props.selectedId === note.id ? "active" : ""}`}
              onClick={() => props.onSelect(note.id)}
            >
              {crumb && (
                <div className="note-card-breadcrumb">
                  <span className="crumb-icon">📓</span> {crumb}
                </div>
              )}
              <div className="note-card-title-row">
                {note.status !== "none" && (
                  <span className={`status-dot ${note.status}`} />
                )}
                <span className="note-card-title">
                  {note.title || "Sans titre"}
                </span>
              </div>
              <div className="note-card-meta">
                <span className="note-card-time">{relativeTime(note.updated_at)}</span>
                {progress && (
                  <span className="note-card-progress">
                    ☑ {progress.done} sur {progress.total}
                  </span>
                )}
                {note.tags.map((t) => (
                  <span key={t} className="chip chip-tag">
                    {t}
                  </span>
                ))}
              </div>
              {text && <div className="note-card-snippet">{text}</div>}
            </div>
          );
        })}
        {props.notes.length === 0 && (
          <div className="note-list-empty">
            <div className="empty-icon">📝</div>
            <div>Aucune note ici</div>
          </div>
        )}
      </div>
    </div>
  );
}
