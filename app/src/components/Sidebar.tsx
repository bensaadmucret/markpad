import { useState } from "react";
import type { Notebook, SyncState, View } from "../types";
import { useTheme, toggleTheme } from "../lib/theme";
import { STATUSES } from "../types";

interface Props {
  notebooks: Notebook[];
  tags: [string, number][];
  statusCounts: [string, number][];
  allCount: number;
  inboxCount: number;
  view: View;
  syncState: SyncState | null;
  syncing: boolean;
  onSelect: (v: View) => void;
  onCreateNotebook: (name: string, parentId: string | null) => void;
  onRenameNotebook: (id: string, name: string) => void;
  onDeleteNotebook: (id: string) => void;
  onSync: () => void;
  onLogout: () => void;
  onShowLogin: () => void;
  onShowCheatsheet: () => void;
}

function NotebookItem({
  nb,
  depth,
  active,
  onSelect,
  onRename,
  onDelete,
  onAddChild,
}: {
  nb: Notebook;
  depth: number;
  active: boolean;
  onSelect: () => void;
  onRename: (name: string) => void;
  onDelete: () => void;
  onAddChild: () => void;
}) {
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(nb.name);

  const submit = () => {
    const trimmed = name.trim();
    if (trimmed && trimmed !== nb.name) onRename(trimmed);
    else setName(nb.name);
    setEditing(false);
  };

  if (editing) {
    return (
      <input
        className="input sidebar-inline-input"
        style={{ marginLeft: 10 + depth * 14 }}
        autoFocus
        value={name}
        onChange={(e) => setName(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") submit();
          if (e.key === "Escape") {
            setName(nb.name);
            setEditing(false);
          }
        }}
        onBlur={submit}
      />
    );
  }

  return (
    <div
      className={`side-row notebook-item ${active ? "active" : ""}`}
      style={{ paddingLeft: 10 + depth * 14 }}
      onClick={onSelect}
    >
      <span className="side-icon">📓</span>
      <span className="side-label">{nb.name}</span>
      <span className="notebook-actions">
        <button
          className="nb-action"
          title="Créer un sous-notebook"
          onClick={(e) => {
            e.stopPropagation();
            onAddChild();
          }}
        >
          +
        </button>
        <button
          className="nb-action"
          title="Renommer"
          onClick={(e) => {
            e.stopPropagation();
            setEditing(true);
          }}
        >
          ✎
        </button>
        <button
          className="nb-action"
          title="Supprimer (les notes retournent dans l'Inbox)"
          onClick={(e) => {
            e.stopPropagation();
            onDelete();
          }}
        >
          ✕
        </button>
      </span>
      <span className="side-count">{nb.note_count || ""}</span>
    </div>
  );
}

function NotebookTree({
  notebooks,
  parentId,
  depth,
  view,
  onSelect,
  onRenameNotebook,
  onDeleteNotebook,
  onCreateNotebook,
}: {
  notebooks: Notebook[];
  parentId: string | null;
  depth: number;
  view: View;
  onSelect: (v: View) => void;
  onRenameNotebook: (id: string, name: string) => void;
  onDeleteNotebook: (id: string) => void;
  onCreateNotebook: (name: string, parentId: string | null) => void;
}) {
  const [addingUnder, setAddingUnder] = useState<string | null>(null);
  const [childName, setChildName] = useState("");

  const submitChild = () => {
    const name = childName.trim();
    if (name && addingUnder !== null) onCreateNotebook(name, addingUnder);
    setChildName("");
    setAddingUnder(null);
  };

  const children = notebooks.filter((nb) => nb.parent_id === parentId);
  return (
    <>
      {children.map((nb) => (
        <div key={nb.id}>
          <NotebookItem
            nb={nb}
            depth={depth}
            active={view.kind === "notebook" && view.id === nb.id}
            onSelect={() => onSelect({ kind: "notebook", id: nb.id })}
            onRename={(name) => onRenameNotebook(nb.id, name)}
            onDelete={() => onDeleteNotebook(nb.id)}
            onAddChild={() => {
              setAddingUnder(nb.id);
              setChildName("");
            }}
          />
          {addingUnder === nb.id && (
            <input
              className="input sidebar-inline-input"
              style={{ marginLeft: 10 + (depth + 1) * 14 }}
              autoFocus
              placeholder="Nom du sous-notebook…"
              value={childName}
              onChange={(e) => setChildName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") submitChild();
                if (e.key === "Escape") setAddingUnder(null);
              }}
              onBlur={submitChild}
            />
          )}
          <NotebookTree
            notebooks={notebooks}
            parentId={nb.id}
            depth={depth + 1}
            view={view}
            onSelect={onSelect}
            onRenameNotebook={onRenameNotebook}
            onDeleteNotebook={onDeleteNotebook}
            onCreateNotebook={onCreateNotebook}
          />
        </div>
      ))}
    </>
  );
}

export default function Sidebar(props: Props) {
  const theme = useTheme();
  const [addingNotebook, setAddingNotebook] = useState(false);
  const [newName, setNewName] = useState("");

  const submitNotebook = () => {
    const name = newName.trim();
    if (name) props.onCreateNotebook(name, null);
    setNewName("");
    setAddingNotebook(false);
  };

  const statusCount = (id: string) =>
    props.statusCounts.find(([s]) => s === id)?.[1] ?? 0;

  const lastSync = props.syncState?.last_sync
    ? new Date(props.syncState.last_sync).toLocaleTimeString()
    : null;

  return (
    <div className="sidebar">
      <div className="sidebar-section">
        <div
          className={`side-row ${props.view.kind === "all" ? "active" : ""}`}
          onClick={() => props.onSelect({ kind: "all" })}
        >
          <span className="side-icon">✦</span>
          <span className="side-label">Toutes les notes</span>
          <span className="side-count">{props.allCount}</span>
        </div>
        <div
          className={`side-row ${
            props.view.kind === "notebook" && !props.notebooks.some(
              (nb) => nb.id === (props.view as { id?: string }).id
            )
              ? ""
              : ""
          }`}
          onClick={() => props.onSelect({ kind: "notebook", id: "inbox" })}
          style={{ display: "none" }}
        />
      </div>

      <div className="sidebar-section">
        <div className="sidebar-heading">
          <span>Notebooks</span>
          <button
            className="heading-action"
            title="Nouveau notebook"
            onClick={() => setAddingNotebook(true)}
          >
            +
          </button>
        </div>
        <div
          className={`side-row ${
            props.view.kind === "notebook" && props.view.id === "inbox" ? "active" : ""
          }`}
          onClick={() => props.onSelect({ kind: "notebook", id: "inbox" })}
        >
          <span className="side-icon">📥</span>
          <span className="side-label">Inbox</span>
          <span className="side-count">{props.inboxCount || ""}</span>
        </div>
        {addingNotebook && (
          <input
            className="input sidebar-inline-input"
            autoFocus
            placeholder="Nom du notebook…"
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submitNotebook();
              if (e.key === "Escape") setAddingNotebook(false);
            }}
            onBlur={submitNotebook}
          />
        )}
        <NotebookTree
          notebooks={props.notebooks}
          parentId={null}
          depth={0}
          view={props.view}
          onSelect={props.onSelect}
          onRenameNotebook={props.onRenameNotebook}
          onDeleteNotebook={props.onDeleteNotebook}
          onCreateNotebook={props.onCreateNotebook}
        />
      </div>

      <div className="sidebar-section">
        <div className="sidebar-heading">
          <span>Statut</span>
        </div>
        {STATUSES.map((s) => {
          const active = props.view.kind === "status" && props.view.status === s.id;
          return (
            <div
              key={s.id}
              className={`side-row ${active ? "active" : ""}`}
              onClick={() => props.onSelect({ kind: "status", status: s.id })}
            >
              <span className={`status-dot ${s.id}`} style={{ marginLeft: 4, marginRight: 7 }} />
              <span className="side-label">{s.label}</span>
              <span className="side-count">{statusCount(s.id) || ""}</span>
            </div>
          );
        })}
      </div>

      <div className="sidebar-section">
        <div className="sidebar-heading">
          <span>Tags</span>
        </div>
        {props.tags.map(([tag, count]) => {
          const active = props.view.kind === "tag" && props.view.tag === tag;
          return (
            <div
              key={tag}
              className={`side-row ${active ? "active" : ""}`}
              onClick={() => props.onSelect({ kind: "tag", tag })}
            >
              <span className="side-icon tag-icon">#</span>
              <span className="side-label">{tag}</span>
              <span className="side-count">{count}</span>
            </div>
          );
        })}
      </div>

      <div className="sidebar-section">
        <div
          className={`side-row ${props.view.kind === "trash" ? "active" : ""}`}
          onClick={() => props.onSelect({ kind: "trash" })}
        >
          <span className="side-icon">🗑</span>
          <span className="side-label">Corbeille</span>
        </div>
      </div>

      <div className="sidebar-footer">
        <button
          className="btn btn-ghost theme-toggle"
          onClick={toggleTheme}
          title={theme === "dark" ? "Passer au thème clair" : "Passer au thème sombre"}
        >
          {theme === "dark" ? "☀️ Clair" : "🌙 Sombre"}
        </button>
        <button
          className="btn btn-ghost cheatsheet-btn"
          onClick={props.onShowCheatsheet}
          title="Pense-bête de la syntaxe Markdown"
        >
          <span className="cheatsheet-icon">?</span> Aide Markdown
        </button>
        {props.syncState?.logged_in ? (
          <>
            <button
              className="btn btn-primary sync-btn"
              onClick={props.onSync}
              disabled={props.syncing}
            >
              {props.syncing ? "⟳ Synchronisation…" : "⟳ Synchroniser"}
            </button>
            <div className="sync-info">
              {lastSync ? `Synchronisé à ${lastSync}` : "Jamais synchronisé"}
            </div>
            <div className="sync-info dim">
              {props.syncState.email} ·{" "}
              <a onClick={props.onLogout} className="link-btn">
                déconnexion
              </a>
            </div>
          </>
        ) : (
          <>
            <button className="btn btn-primary sync-btn" onClick={props.onShowLogin}>
              Se connecter pour synchroniser
            </button>
            <div className="sync-info dim">Hors ligne — non connecté</div>
          </>
        )}
      </div>
    </div>
  );
}
