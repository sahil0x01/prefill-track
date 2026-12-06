#!/usr/bin/env bash
# Dump the production PostgreSQL database for prefill-track.
# Intended for cron on the VPS; keeps 14 daily compressed dumps in /root/backups.
set -euo pipefail

container="${TRACK_DB_CONTAINER:-prefill-track-prod-track-postgres-1}"
dir="${BACKUP_DIR:-/root/backups}"
days="${BACKUP_DAYS:-14}"
stamp="$(date +%Y%m%d-%H%M%S)"

mkdir -p "$dir"
docker exec "$container" pg_dump -U prefill -d prefill | gzip > "$dir/prefill-track-$stamp.sql.gz"

# A dump that cannot be listed is not a backup.
gzip -t "$dir/prefill-track-$stamp.sql.gz"
find "$dir" -name 'prefill-track-*.sql.gz' -mtime +"$days" -delete
echo "wrote $dir/prefill-track-$stamp.sql.gz"
