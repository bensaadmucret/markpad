# Architecture technique

## Vue d'ensemble

```
┌─────────────────────────────────────────────────────────┐
│  app/ — Application desktop                             │
│                                                         │
│  React 18 / TypeScript (UI)                             │
│       │  IPC (invoke)                                   │
│       ▼                                                 │
│  Core Rust (Tauri v2)                                   │
│       ├── SQLite local : notes, notebooks, FTS5, meta   │
│       ├── moteur de sync (push/pull, tombstones)        │
│       └── reqwest → HTTPS/JSON                          │
└───────────────────────┬─────────────────────────────────┘
                        │
                        ▼
┌─────────────────────────────────────────────────────────┐
│  server/ — Serveur de synchronisation                   │
│                                                         │
│  axum (Rust)                                            │
│       ├── /auth/register · /auth/login   (JWT, argon2)  │
│       ├── /sync/push · /sync/pull        (delta sync)   │
│       └── DELETE /sync/notes/{id}        (purge)        │
│       ▼                                                 │
│  PostgreSQL (sqlx, migrations auto au démarrage)        │
└─────────────────────────────────────────────────────────┘
```

## Choix techniques et raisons

| Choix | Raison |
|---|---|
| **Tauri v2** plutôt qu'Electron | webview système, pas de Chromium embarqué → binaire ~10 Mo, mémoire faible |
| **SQLite local + FTS5** | offline-first réel : recherche plein texte instantanée sans réseau |
| **Rust des deux côtés** | un seul langage, types partagés (NoteWire…), performance |
| **dirty flags** | sync incrémentale simple et robuste, reprise sur erreur gratuite |
| **last-write-wins** | résolution de conflits déterministe, suffisante pour du single-user multi-appareils |
| **tombstones (`purged_ids`)** | la suppression définitive doit survivre à la sync — sinon la note ressuscite au prochain pull |
| **argon2 optimisé en dev** | `[profile.dev.package.argon2] opt-level = 3` — sinon ~7 s par login en debug |

## Schéma local (SQLite, appareil)

```
notes       id · notebook_id · title · content · tags(json) · status
            created_at · updated_at · deleted · dirty
notebooks   id · name · parent_id · updated_at · deleted · dirty
notes_fts   virtual table FTS5 (id UNINDEXED, title, content)
meta        key/value — token JWT, server_url, last_sync, email
purged_ids  id · purged_at · synced      (tombstones)
```

- `dirty = 1` → ligne modifiée localement, à pousser
- `deleted` → suppression logique (corbeille), synchronisée
- `purged_ids` → suppression physique, jamais re-téléchargée

## Frontend

```
src/
├── styles/design-system.css   tokens (couleurs, statuts, espacements) + composants
├── components/
│   ├── Sidebar.tsx            navigation : notebooks, statuts, tags, corbeille
│   ├── NoteList.tsx           cartes : statut, chips, progression tâches
│   ├── Editor.tsx             CodeMirror 6 live-stylé + aperçu markdown-it
│   ├── ConfirmDialog.tsx      modale de confirmation (actions destructives)
│   └── LoginScreen.tsx        auth / mode hors ligne
├── api.ts                     pont invoke() vers les commandes Rust
└── types.ts                   Note, Notebook, View, SyncState, STATUSES
```

### Éditeur live-stylé

L'éditeur utilise un `HighlightStyle` CodeMirror personnalisé : le texte source
Markdown reste présent, mais les titres sont agrandis et colorés, les marques
de syntaxe (`#`, `**`, `` ` ``) sont atténuées. Le même document sert pour
l'édition et l'aperçu — bascule sans perte d'état car l'éditeur reste monté
(masqué en CSS) en mode aperçu.

## Build et dev

```
app/      npm run tauri dev     — vite + recompile le core Rust au changement
server/   cargo run             — migrations sqlx automatiques au démarrage
```
