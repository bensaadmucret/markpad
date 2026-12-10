export interface Note {
  id: string;
  notebook_id: string | null;
  title: string;
  content: string;
  tags: string[];
  status: string;
  created_at: number;
  updated_at: number;
  deleted: boolean;
}

export interface Notebook {
  id: string;
  name: string;
  parent_id: string | null;
  updated_at: number;
  deleted: boolean;
  note_count: number;
}

export interface SyncState {
  logged_in: boolean;
  email: string | null;
  server_url: string | null;
  last_sync: number | null;
}

export type View =
  | { kind: "all" }
  | { kind: "notebook"; id: string }
  | { kind: "tag"; tag: string }
  | { kind: "status"; status: string }
  | { kind: "trash" }
  | { kind: "search"; query: string };

export const STATUSES = [
  { id: "active", label: "Active" },
  { id: "onhold", label: "En pause" },
  { id: "completed", label: "Terminé" },
  { id: "dropped", label: "Abandonné" },
] as const;
