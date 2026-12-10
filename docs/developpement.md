# Guide de développement

## Structure du dépôt

```
├── app/                  application desktop
│   ├── src/              frontend React/TS
│   ├── src-tauri/        core Rust (Tauri v2)
│   └── package.json
├── server/               serveur de sync
│   ├── src/main.rs       routes + logique (axum)
│   └── migrations/       schéma PostgreSQL (auto-appliqué)
└── docs/                 cette documentation
```

## Conventions du code

- **Frontend** : tokens du design system (`styles/design-system.css`) — ne
  jamais hardcoder de couleur, utiliser `var(--token)`
- **Actions destructives** : toujours passer par `ConfirmDialog`, jamais de
  suppression directe
- **Backend Rust** : toute mutation locale marque `dirty = 1` — c'est le
  contrat de sync
- **Wire protocol** : les structs `NoteWire`/`NotebookWire` sont le contrat
  client/serveur — toute évolution doit rester rétrocompatible
  (`#[serde(default)]` sur les nouveaux champs)

## Ajouter un champ sur les notes — checklist

1. `ALTER TABLE` local dans `init_schema` (lib.rs) — les DB existantes
   migrent par `ALTER ... .ok()` (idempotent)
2. Migration SQL côté serveur (appliquée au démarrage)
3. `NoteWire` avec `#[serde(default)]` pour la compat ascendante
4. Types TS (`types.ts`) + affichage

Exemple réel : la colonne `status` a suivi exactement ce chemin.

## Idées d'évolution (non implémentées)

| Feature | Notes |
|---|---|
| Palette de commandes (⌘K) | recherche floue notes/notebooks/actions |
| Mermaid | diagrammes dans les blocs ```mermaid (markdown-it plugin) |
| KaTeX | formules mathématiques |
| Mode Vim | `@replit/codemirror-vim` — quasi plug-and-play |
| Export HTML/PDF | rendu markdown-it déjà disponible |
| Import dossier .md | scan + insert en masse |
| Chiffrement E2E | chiffrer `content` côté client avant push — le serveur ne voit que du chiffré |
| Tombstones serveur | propagation multi-appareils des purges |

## Tests de parcours utilisateur

Parcours à vérifier après toute modification structurelle :

1. Créer une note complexe (titres, code, tâches) → éditer → split → aperçu,
   vérifier que rien ne se perd entre les modes
2. Organiser : créer notebook + sous-notebook, déplacer des notes, statuts, tags
3. Supprimer une note → corbeille → restaurer, puis supprimer définitivement
4. Modifier pendant une sync → aucune perte
5. Hors ligne : couper le réseau, éditer, reconnecter → tout part en sync
