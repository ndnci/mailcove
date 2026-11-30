# Backup and upgrades

## Backup

All state lives in one SQLite database (`/data/mailcove.db` in Docker). Take a consistent copy
while Mailcove runs with SQLite's online backup:

```sh
docker run --rm -v mailcove-data:/data -v "$PWD":/backup alpine \
  sh -c 'apk add -q sqlite && sqlite3 /data/mailcove.db ".backup /backup/mailcove-$(date +%F).db"'
```

To restore, stop Mailcove, replace `mailcove.db` (and delete stale `-wal`/`-shm` files), start it.

For a portable export of messages only, use [mbox export](../guide/import-export).

## Upgrades

```sh
docker compose pull && docker compose up -d
```

Database migrations run automatically at start-up, inside a transaction. Migrations are only
ever added, never edited, so upgrading across several versions is safe; downgrading is not
supported — back up first.
