# Installation & développement

## Prérequis

| Outil | Version |
|---|---|
| Rust (stable) | ≥ 1.77 |
| Node.js | ≥ 18 |
| PostgreSQL | ≥ 14 — local, Docker, ou hébergé (ex. Neon gratuit) |

## Serveur de synchronisation

```sh
cd server
cp .env.example .env
```

Renseigner `.env` :

```
DATABASE_URL=postgres://user:password@host:5432/inkdrop
JWT_SECRET=<chaîne aléatoire longue>
PORT=4000
```

Puis :

```sh
cargo run            # dev — migrations automatiques au démarrage
cargo run --release  # production
```

Vérification : `curl http://localhost:4000/health` → `ok`

### PostgreSQL de test en Docker

```sh
docker run -d --name markpad-pg \
  -e POSTGRES_PASSWORD=testpass -e POSTGRES_DB=inkdrop \
  -p 5433:5432 postgres:16
```

### Neon (hébergé gratuit)

1. Créer un projet sur [neon.tech](https://neon.tech)
2. Copier l'URL de connexion dans `DATABASE_URL` — garder `?sslmode=require`

## Application desktop

```sh
cd app
npm install
npm run tauri dev     — premier build long (~1 h sur machine modeste,
                        incrémental ensuite)
```

### Première utilisation

1. L'écran de connexion propose : serveur de sync + compte, ou **hors ligne**
2. Le mode hors ligne n'est pas un tunnel — le bouton de connexion reste
   accessible en bas de la sidebar

## Qualité / vérifications

```sh
cd app && npx tsc --noEmit      — types TypeScript
cd app/src-tauri && cargo check — core Rust
cd server && cargo check        — serveur
```

## Pièges connus de cette machine de dev

- **argon2 en debug** : sans `opt-level = 3` sur les crates crypto
  (déjà configuré dans `server/Cargo.toml`), chaque login prend ~7 s
- **Docker Desktop lent** sur macOS ancien : la latence des requêtes Postgres
  vient de la VM, pas du code — Neon est quasi instantané en comparaison
