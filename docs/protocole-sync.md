# Protocole de synchronisation

## Principes

1. **Offline-first** : l'appareil local est la source de vérité immédiate,
   le serveur est le point de convergence entre appareils
2. **Delta sync** : seuls les changements depuis `last_sync` transitent
3. **Last-write-wins** par `updated_at` (résolution de conflits déterministe)
4. **Pas de réécriture pendant une édition** : le dirty flag n'est effacé
   qu'après confirmation serveur

## Endpoints

Tous les endpoints `/sync/*` exigent `Authorization: Bearer <jwt>`.

### `POST /auth/register` · `POST /auth/login`

```json
{ "email": "...", "password": "..." }
→ { "token": "<jwt>", "user_id": "..." }
```

### `POST /sync/push`

Corps :

```json
{
  "notes":     [{ "id", "notebook_id", "title", "content", "tags": [],
                  "status", "created_at", "updated_at", "deleted" }],
  "notebooks": [{ "id", "name", "parent_id", "updated_at", "deleted" }]
}
```

Horodatages en RFC 3339. Le serveur n'écrase une ligne que si l'entrante
est plus récente (`WHERE updated_at < EXCLUDED.updated_at`).

### `GET /sync/pull?since=<millisecondes_epoch>`

> Le paramètre `since` est un **entier en millisecondes epoch** (ex. `since=1704067200000`), pas une date RFC3339 : le `+` des fuseaux horaires est interprété comme un espace dans une query string, ce qui corrompait la date. Un entier ne pose aucun problème d'encodage.

```json
→ { "notes": [...], "notebooks": [...], "server_time": "<rfc3339>" }
```

- Sans `since` : sync complète (première connexion)
- `server_time` devient le prochain `last_sync` — on utilise l'horloge
  **serveur** comme curseur, pas celle du client (dérive d'horloge)

### `DELETE /sync/notes/{id}` — purge

Suppression physique côté serveur. `204` en succès, `404` accepté comme
succès (déjà parti). Le client rejoue les purges en échec à chaque sync
(file d'attente `purged_ids.synced = 0`).

## Cycle complet côté client

```
sync_now()
  1. flush purges      DELETE /sync/notes/{id} pour chaque tombstone en attente
  2. push              lignes dirty = 1 (notes + notebooks)
                       dirty effacé SEULEMENT si le serveur confirme
  3. pull              tout depuis last_sync
                       ├─ id ∈ purged_ids ? → ignoré (jamais de résurrection)
                       └─ upsert si remote plus récent ET ligne locale non dirty
  4. last_sync = server_time
```

## Course critique évitée

Si l'utilisateur modifie une note **pendant** la sync, son dirty flag reste
à 1 : le pull n'écrase pas une ligne dirty, et la modification repart au
push suivant. Aucune perte de frappe.

## Limites connues (choix assumés)

- **Pas de propagation multi-appareils de la purge** : si un second appareil
  possède la note purgée et la repousse, elle réapparaît sur le serveur.
  Une vraie propagation exigerait des tombstones côté serveur.
- **last-write-wins** peut perdre une version intermédiaire en cas d'édition
  simultanée réelle sur deux appareils — acceptable en usage mono-utilisateur,
  un CRDT ou une copie-de-conflit serait l'évolution naturelle.
