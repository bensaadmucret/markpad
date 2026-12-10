# Markpad

Application desktop de prise de notes en **Markdown**, légère et rapide, avec
synchronisation cloud **offline-first**. Interface sombre soignée, édition live
stylée, organisation par notebooks, statuts et tags.

## Fonctionnalités

### Édition
- Éditeur Markdown **live-stylé** (CodeMirror 6) : les titres, le gras et
  l'italique sont mis en forme directement pendant la frappe, les marqueurs de
  syntaxe sont atténués
- Trois modes d'affichage : **Éditer**, **Côte à côte** (édition + aperçu),
  **Aperçu** — avec conservation du curseur et du contenu entre les modes
- Rendu Markdown complet : titres, listes, tableaux, blocs de code avec
  coloration syntaxique (highlight.js), listes de tâches
- Champ titre dédié, sauvegarde automatique instantanée

### Organisation
- **Notebooks** imbriqués (arborescence à plusieurs niveaux) avec compteurs,
  renommage en ligne et suppression sécurisée
- **Inbox** : les notes sans notebook ont leur vue dédiée
- **Statuts de notes** : Active, En pause, Terminé, Abandonné — pastilles
  colorées, filtrage par statut, compteurs dans la barre latérale
- **Tags** avec compteurs d'utilisation
- **Corbeille** : suppression en deux temps — mise à la corbeille (restaurable)
  puis suppression définitive, chaque action destructive demande confirmation
- Progression des tâches affichée sur les cartes de notes (« 2 of 4 »)

### Recherche & performance
- Recherche **plein texte instantanée** (SQLite FTS5), y compris hors ligne
- Application native légère : core Rust, pas de Chromium embarqué (webview
  système via Tauri v2)

### Synchronisation
- **Offline-first** : toutes les données vivent dans SQLite local ; la sync
  pousse/tire les changements en arrière-plan toutes les 30 s
- Sync incrémentale (delta par horodatage), résolution de conflits
  last-write-wins
- Pas de perte de données : les modifications faites pendant une sync sont
  préservées et repartent au cycle suivant
- Les suppressions définitives se propagent au serveur grâce à un système de
  tombstones — une note purgée ne ressuscite jamais
- Authentification par JWT, mots de passe hashés avec argon2

## Architecture

```
├── app/      Application desktop
│             Tauri v2 (core Rust) + React 18 / TypeScript
│             CodeMirror 6 + markdown-it · SQLite local (FTS5)
│
└── server/   Serveur de synchronisation
              Rust (axum) + PostgreSQL (sqlx) · auth JWT + argon2
```

```
┌──────────────────────────┐   HTTPS    ┌───────────────────────────┐
│  App desktop             │  JSON      │  Serveur de sync          │
│  SQLite local + FTS5     │ ─────────► │  axum + PostgreSQL        │
│  offline-first, dirty    ◄─────────   │  push/pull incrémental    │
│  flags, tombstones       │   delta    │  JWT + argon2             │
└──────────────────────────┘            └───────────────────────────┘
```

## Démarrage

### Prérequis
- Rust stable, Node.js 18+, PostgreSQL (local ou hébergé, ex. Neon)

### Serveur de synchronisation

```sh
cd server
cp .env.example .env    # renseigner DATABASE_URL et JWT_SECRET
cargo run               # écoute sur :4000, migrations automatiques
```

### Application desktop

```sh
cd app
npm install
npm run tauri dev
```

Au premier lancement : créer un compte (ou se connecter) avec l'URL du serveur
de sync — ou continuer hors ligne, la connexion reste possible ensuite.

## Structure technique remarquable

- `app/src/styles/design-system.css` — design system complet : tokens de
  couleurs/espacements, composants (chips, boutons, modales)
- `app/src-tauri/src/lib.rs` — core Rust : schéma SQLite, commandes Tauri,
  moteur de synchronisation
- `server/migrations/` — schéma PostgreSQL appliqué automatiquement au démarrage

## Documentation

- [`docs/installation.md`](docs/installation.md) — installation détaillée et pièges connus
- [`docs/architecture.md`](docs/architecture.md) — architecture technique complète
- [`docs/protocole-sync.md`](docs/protocole-sync.md) — protocole de synchronisation
- [`docs/developpement.md`](docs/developpement.md) — conventions et évolutions

## Licence

Projet personnel — usage libre.
