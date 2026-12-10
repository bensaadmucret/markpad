import { invoke } from "@tauri-apps/api/core";
import type { Note, Notebook, SyncState } from "./types";

export const api = {
  listNotebooks: () => invoke<Notebook[]>("list_notebooks"),
  createNotebook: (name: string, parentId: string | null) =>
    invoke<Notebook>("create_notebook", { name, parentId }),
  renameNotebook: (id: string, name: string) =>
    invoke<void>("rename_notebook", { id, name }),
  deleteNotebook: (id: string) => invoke<void>("delete_notebook", { id }),

  listNotes: (
    notebookId: string | null,
    tag: string | null,
    trashed: boolean,
    status: string | null = null
  ) => invoke<Note[]>("list_notes", { notebookId, tag, trashed, status }),
  createNote: (notebookId: string | null) =>
    invoke<Note>("create_note", { notebookId }),
  updateNote: (id: string, title: string, content: string, tags: string[]) =>
    invoke<void>("update_note", { id, title, content, tags }),
  moveNote: (id: string, notebookId: string | null) =>
    invoke<void>("move_note", { id, notebookId }),
  setNoteDeleted: (id: string, deleted: boolean) =>
    invoke<void>("set_note_deleted", { id, deleted }),
  purgeNote: (id: string) => invoke<void>("purge_note", { id }),
  setNoteStatus: (id: string, status: string) =>
    invoke<void>("set_note_status", { id, status }),
  countByStatus: () => invoke<[string, number][]>("count_by_status"),
  searchNotes: (query: string) => invoke<Note[]>("search_notes", { query }),
  countAllNotes: () => invoke<number>("count_all_notes"),
  countInboxNotes: () => invoke<number>("count_inbox_notes"),
  listTags: () => invoke<[string, number][]>("list_tags"),

  getSyncState: () => invoke<SyncState>("get_sync_state"),
  auth: (serverUrl: string, email: string, password: string, register: boolean) =>
    invoke<void>("auth", { serverUrl, email, password, register }),
  logout: () => invoke<void>("logout"),
  syncNow: () =>
    invoke<{ pushed: number; pulled: number; server_time: string }>("sync_now"),
};
