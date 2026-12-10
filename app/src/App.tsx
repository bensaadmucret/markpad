import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api";
import type { Note, Notebook, SyncState, View } from "./types";
import { STATUSES } from "./types";
import Sidebar from "./components/Sidebar";
import NoteList from "./components/NoteList";
import Editor from "./components/Editor";
import LoginScreen from "./components/LoginScreen";
import ConfirmDialog, { type ConfirmRequest } from "./components/ConfirmDialog";
import CheatsheetPanel, { type Snippet } from "./components/CheatsheetPanel";
import "./App.css";

export default function App() {
  const [notebooks, setNotebooks] = useState<Notebook[]>([]);
  const [allCount, setAllCount] = useState(0);
  const [inboxCount, setInboxCount] = useState(0);
  const [statusCounts, setStatusCounts] = useState<[string, number][]>([]);
  const [tags, setTags] = useState<[string, number][]>([]);
  const [notes, setNotes] = useState<Note[]>([]);
  const [view, setView] = useState<View>({ kind: "all" });
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [syncState, setSyncState] = useState<SyncState | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [showLogin, setShowLogin] = useState<boolean | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [confirm, setConfirm] = useState<ConfirmRequest | null>(null);
  const [cheatsheetOpen, setCheatsheetOpen] = useState(false);
  const [insertRequest, setInsertRequest] = useState<{ snippet: Snippet; n: number } | null>(null);
  const saveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const viewRef = useRef(view);
  viewRef.current = view;

  const refreshMeta = useCallback(async () => {
    // all independent — run in parallel instead of 6 sequential round-trips
    const [nbs, all, inbox, sc, tg, ss] = await Promise.all([
      api.listNotebooks(),
      api.countAllNotes(),
      api.countInboxNotes(),
      api.countByStatus(),
      api.listTags(),
      api.getSyncState(),
    ]);
    setNotebooks(nbs);
    setAllCount(all);
    setInboxCount(inbox);
    setStatusCounts(sc);
    setTags(tg);
    setSyncState(ss);
  }, []);

  const refreshNotes = useCallback(
    async (v: View) => {
      if (v.kind === "search") {
        setNotes(await api.searchNotes(v.query));
      } else {
        let notes = await api.listNotes(
          v.kind === "notebook" && v.id !== "inbox" ? v.id : null,
          v.kind === "tag" ? v.tag : null,
          v.kind === "trash",
          v.kind === "status" ? v.status : null
        );
        if (v.kind === "notebook" && v.id === "inbox") {
          notes = notes.filter((n) => !n.notebook_id);
        }
        setNotes(notes);
      }
    },
    []
  );

  useEffect(() => {
    (async () => {
      const state = await api.getSyncState();
      setSyncState(state);
      setShowLogin(!state.logged_in);
      await refreshMeta();
      await refreshNotes(view);
    })();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const selectView = useCallback(
    async (v: View) => {
      setView(v);
      setSearchQuery("");
      await refreshNotes(v);
    },
    [refreshNotes]
  );

  const onSearch = useCallback(
    async (q: string) => {
      setSearchQuery(q);
      if (!q.trim()) {
        await refreshNotes(view);
      } else {
        setNotes(await api.searchNotes(q));
      }
    },
    [view, refreshNotes]
  );

  const selectedNote = notes.find((n) => n.id === selectedId) ?? null;

  const createNote = async () => {
    // creating from trash or search lands in "all notes" instead of being invisible
    const targetView: View =
      view.kind === "trash" || view.kind === "search" ? { kind: "all" } : view;
    const nbId =
      targetView.kind === "notebook" && targetView.id !== "inbox" ? targetView.id : null;
    const note = await api.createNote(nbId);
    // creating from a tag view tags the note so it matches the current filter
    if (targetView.kind === "tag") {
      await api.updateNote(note.id, "", "", [targetView.tag]);
      note.tags = [targetView.tag];
    }
    if (targetView !== view) setView(targetView);
    await refreshNotes(targetView);
    await refreshMeta();
    setSelectedId(note.id);
  };

  // debounced autosave — a pending save is never cancelled by switching notes:
  // it is flushed immediately before a different note starts its own timer
  const pendingSave = useRef<{ id: string; flush: () => void } | null>(null);

  const changeNote = useCallback(
    (id: string, title: string, content: string, tagsArr: string[]) => {
      setNotes((prev) =>
        prev.map((n) =>
          n.id === id ? { ...n, title, content, tags: tagsArr } : n
        )
      );
      // flush the previous note's pending save immediately if switching context
      if (pendingSave.current && pendingSave.current.id !== id) {
        pendingSave.current.flush();
      }
      if (saveTimer.current) clearTimeout(saveTimer.current);
      const doSave = async () => {
        await api.updateNote(id, title, content, tagsArr);
        await refreshMeta();
        scheduleSync();
      };
      saveTimer.current = setTimeout(() => {
        pendingSave.current = null;
        void doSave();
      }, 500);
      pendingSave.current = {
        id,
        flush: () => {
          if (saveTimer.current) clearTimeout(saveTimer.current);
          pendingSave.current = null;
          void doSave();
        },
      };
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [refreshMeta]
  );

  const moveNote = async (id: string, notebookId: string | null) => {
    await api.moveNote(id, notebookId);
    await refreshNotes(view);
    await refreshMeta();
  };

  const setNoteStatus = async (id: string, status: string) => {
    setNotes((prev) => prev.map((n) => (n.id === id ? { ...n, status } : n)));
    await api.setNoteStatus(id, status);
    await refreshMeta();
  };

  const deleteNote = (id: string) => {
    const note = notes.find((n) => n.id === id);
    setConfirm({
      title: "Mettre à la corbeille ?",
      message: `« ${note?.title || "Sans titre"} » sera déplacée dans la corbeille. Tu pourras la restaurer depuis là-bas.`,
      confirmLabel: "Mettre à la corbeille",
      onConfirm: async () => {
        await api.setNoteDeleted(id, true);
        if (selectedId === id) setSelectedId(null);
        await refreshNotes(viewRef.current);
        await refreshMeta();
      },
    });
  };

  const purgeNote = (id: string) => {
    const note = notes.find((n) => n.id === id);
    setConfirm({
      title: "Supprimer définitivement ?",
      message: `« ${note?.title || "Sans titre"} » sera effacée pour de bon, sur cet appareil et sur le serveur. Cette action est irréversible.`,
      confirmLabel: "Supprimer définitivement",
      danger: true,
      onConfirm: async () => {
        await api.purgeNote(id);
        if (selectedId === id) setSelectedId(null);
        await refreshNotes(viewRef.current);
        await refreshMeta();
      },
    });
  };

  const restoreNote = async (id: string) => {
    await api.setNoteDeleted(id, false);
    await refreshNotes(view);
    await refreshMeta();
  };

  const createNotebook = async (name: string, parentId: string | null) => {
    await api.createNotebook(name, parentId);
    await refreshMeta();
  };

  const renameNotebook = async (id: string, name: string) => {
    await api.renameNotebook(id, name);
    await refreshMeta();
  };

  const deleteNotebook = (id: string) => {
    const nb = notebooks.find((n) => n.id === id);
    setConfirm({
      title: `Supprimer le notebook « ${nb?.name ?? ""} » ?`,
      message: "Les notes qu'il contient ne seront pas supprimées : elles retourneront dans l'Inbox. Les sous-notebooks deviendront des notebooks de premier niveau.",
      confirmLabel: "Supprimer le notebook",
      danger: true,
      onConfirm: async () => {
        await api.deleteNotebook(id);
        if (viewRef.current.kind === "notebook" && viewRef.current.id === id) {
          await selectView({ kind: "all" });
        } else {
          await refreshNotes(viewRef.current);
        }
        await refreshMeta();
      },
    });
  };

  const doSync = useCallback(async (silent = false) => {
    setSyncing(true);
    try {
      await api.syncNow();
      await refreshMeta();
      await refreshNotes(viewRef.current);
    } catch (e) {
      if (!silent) alert(typeof e === "string" ? e : String(e));
    } finally {
      setSyncing(false);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refreshMeta, refreshNotes]);

  // automatic sync: debounced after edits + every 30s while logged in
  const syncTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const scheduleSync = useCallback(() => {
    if (syncTimer.current) clearTimeout(syncTimer.current);
    syncTimer.current = setTimeout(() => {
      void doSync(true);
    }, 8000);
  }, [doSync]);

  useEffect(() => {
    const interval = setInterval(() => {
      void (async () => {
        const state = await api.getSyncState();
        if (state.logged_in) void doSync(true);
      })();
    }, 30000);
    return () => clearInterval(interval);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const doAuth = async (
    serverUrl: string,
    email: string,
    password: string,
    register: boolean
  ) => {
    await api.auth(serverUrl, email, password, register);
    setShowLogin(false);
    await refreshMeta();
    try {
      await api.syncNow();
      await refreshNotes(view);
    } catch {
      /* first sync may be empty */
    }
  };

  const doLogout = async () => {
    await api.logout();
    await refreshMeta();
  };

  if (showLogin === null) return null;
  if (showLogin) {
    return <LoginScreen onAuth={doAuth} onSkip={() => setShowLogin(false)} />;
  }

  const viewTitle =
    view.kind === "all"
      ? "Toutes les notes"
      : view.kind === "trash"
        ? "Corbeille"
        : view.kind === "tag"
          ? `#${view.tag}`
          : view.kind === "status"
            ? (STATUSES.find((s) => s.id === view.status)?.label ?? view.status)
            : view.kind === "notebook" && view.id === "inbox"
              ? "Inbox"
              : (notebooks.find((nb) => nb.id === (view as { id?: string }).id)?.name ??
                "Notes");

  return (
    <div className="app-shell">
      <Sidebar
        notebooks={notebooks}
        tags={tags}
        statusCounts={statusCounts}
        allCount={allCount}
        inboxCount={inboxCount}
        view={view}
        syncState={syncState}
        syncing={syncing}
        onSelect={selectView}
        onCreateNotebook={createNotebook}
        onRenameNotebook={renameNotebook}
        onDeleteNotebook={deleteNotebook}
        onSync={() => doSync(false)}
        onShowLogin={() => setShowLogin(true)}
        onShowCheatsheet={() => setCheatsheetOpen((v) => !v)}
        onLogout={doLogout}
      />
      <NoteList
        notes={notes}
        notebooks={notebooks}
        selectedId={selectedId}
        title={viewTitle}
        trashed={view.kind === "trash"}
        searchQuery={searchQuery}
        onSelect={setSelectedId}
        onCreate={createNote}
        onSearch={onSearch}
      />
      {selectedNote ? (
        <Editor
          key={selectedNote.id}
          note={selectedNote}
          notebooks={notebooks}
          trashed={view.kind === "trash"}
          onChange={changeNote}
          onMove={moveNote}
          onSetStatus={setNoteStatus}
          onDelete={deleteNote}
          onPurge={purgeNote}
          onRestore={restoreNote}
          insertRequest={insertRequest}
        />
      ) : (
        <div className="editor-empty">
          <p>Sélectionne une note ou crée-en une nouvelle</p>
        </div>
      )}
      {cheatsheetOpen && (
        <CheatsheetPanel
          canInsert={!!selectedNote && view.kind !== "trash"}
          onInsert={(snippet) => setInsertRequest({ snippet, n: Date.now() })}
          onClose={() => setCheatsheetOpen(false)}
        />
      )}
      {confirm && (
        <ConfirmDialog
          request={confirm}
          onClose={() => setConfirm(null)}
        />
      )}
    </div>
  );
}
