#!/usr/bin/env bash
# Dump prefill-track's data from production. It lives in the `prefill_track`
# schema of the shared Postgres run by the code stack.
# Intended for cron on the VPS; keeps 14 daily compressed dumps in /root/backups.
set -euo pipefail

container="${TRACK_DB_CONTAINER:-prefill-code-prod-postgres-1}"
schema="${TRACK_DB_SCHEMA:-prefill_track}"
dir="${BACKUP_DIR:-/root/backups}"
days="${BACKUP_DAYS:-14}"
stamp="$(date +%Y%m%d-%H%M%S)"

mkdir -p "$dir"
docker exec "$container" pg_dump -U prefill -d prefill -n "$schema" | gzip > "$dir/prefill-track-$stamp.sql.gz"

# A dump that cannot be listed is not a backup.
gzip -t "$dir/prefill-track-$stamp.sql.gz"
find "$dir" -name 'prefill-track-*.sql.gz' -mtime +"$days" -delete
echo "wrote $dir/prefill-track-$stamp.sql.gz"
