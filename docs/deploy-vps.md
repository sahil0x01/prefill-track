# Deploying prefill-track on the VPS

Production runs at <https://track.prefill.here> on the Racknerd VPS that already
serves `code.prefill.here`. The track stack is separate from the code stack; the
shared pieces are the Caddy container, its Docker network and the Postgres
container.

Every prefill product uses the code stack's Postgres (`postgres` on
`prefill-code-prod_default`, database `prefill`) and keeps its tables in its own
schema behind its own login. Track uses schema `prefill_track` and login
`prefill_track`, whose `search_path` is set to that schema, so the app and its
sqlx migrations need no schema-specific code. The login owns only its schema and
cannot read other products' tables.

> **Keep the app service named `track-app`.** This stack joins
> `prefill-code-prod_default`, where the code stack already has a service named
> `app`. Naming this service `app` registers a second `app` DNS alias on that
> network, and Caddy's `code.prefill.here` site (`reverse_proxy app:3000`) then
> round-robins between the code and track apps, so `code.prefill.here`
> intermittently serves the track app. Caddy must reach this stack through the
> `track` alias (`reverse_proxy track:3000`); never add an `app` alias. Any new
> service joining this network also needs a unique name. The name `postgres`
> belongs to the code stack's database.

## Layout on the server

| Path | Purpose |
| --- | --- |
| `/opt/prefill-track` | This repository |
| `/opt/prefill-track/.env` | Production secrets, mode `600`, never committed |
| `/opt/prefill-code/Caddyfile` | Caddy config shared with the code app |

The compose stack creates the `prefill-track-prod_uploads` volume; the
database lives in the code stack's Postgres volume. Production uses the same Cloudflare R2
account as `prefill-code` but a separate bucket, `prefill-track`; set the
`R2_*` variables in `.env` to configure it.

## First deploy

```bash
# On the server
git clone https://github.com/sahil0x01/prefill-track.git /opt/prefill-track
cd /opt/prefill-track
cp .env.example .env
chmod 600 .env
```

Create the login and schema once in the shared Postgres:

```bash
docker exec -i prefill-code-prod-postgres-1 psql -U prefill -d prefill -v pw="$(openssl rand -hex 24)" <<'SQL'
CREATE ROLE prefill_track LOGIN PASSWORD :'pw';
ALTER ROLE prefill_track SET search_path = prefill_track;
CREATE SCHEMA prefill_track AUTHORIZATION prefill_track;
\echo use this password in DATABASE_URL: :pw
SQL
```

Set at least:

```dotenv
DATABASE_URL=postgres://prefill_track:<that password>@postgres:5432/prefill
JOURNAL_ENCRYPTION_KEY=<openssl rand -hex 32>
APP_BASE_URL=https://track.prefill.here
SESSION_COOKIE_SECURE=true
EMAIL_TRANSPORT=resend
RESEND_API_KEY=<Resend key with prefill.here verified>
EMAIL_FROM=prefill <hi@prefill.here>
RUST_LOG=prefill=info,topcoat=warn
```

Keep `JOURNAL_ENCRYPTION_KEY` forever: journal entries cannot be decrypted
without it.

Add the site to `/opt/prefill-code/Caddyfile`:

```caddyfile
track.prefill.here {
	encode zstd gzip
	reverse_proxy track:3000
}
```

Validate and reload Caddy:

```bash
docker exec prefill-code-prod-caddy-1 caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
docker exec prefill-code-prod-caddy-1 caddy reload --config /etc/caddy/Caddyfile --adapter caddyfile
```

Build and start the stack:

```bash
cd /opt/prefill-track
docker compose -f docker-compose.prod.yml up -d --build
curl -fsS https://track.prefill.here/health
```

Caddy obtains the TLS certificate on the first HTTPS request.

## Update

```bash
cd /opt/prefill-track
git pull --ff-only
docker compose -f docker-compose.prod.yml up -d --build
curl -fsS https://track.prefill.here/health
```

The production service is `track-app`; its container is
`prefill-track-prod-track-app-1`. Follow logs with:

```bash
docker compose -f docker-compose.prod.yml logs -f track-app
```

Do not rename the service to `app` or add an `app` network alias. The dev
`docker-compose.yml` may keep using `app` because it runs on an isolated
network. Test track at <https://track.prefill.here>, never at
`code.prefill.here`.

Migrations run automatically when the app boots. Take a database backup before
pulling a release that changes the schema:

```bash
/opt/prefill-track/scripts/backup.sh
```

Install it as a daily cron job:

```cron
40 3 * * * root /opt/prefill-track/scripts/backup.sh >> /var/log/prefill-track-backup.log 2>&1
```

It dumps only the `prefill_track` schema and keeps 14 days of compressed dumps
in `/root/backups`. Restore one into the shared database with
`gunzip -c <file> | docker exec -i prefill-code-prod-postgres-1 psql -U prefill -d prefill`
after dropping the schema. The code stack's nightly backup also covers it,
because it dumps the whole `prefill` database.

## Verify

```bash
BASE_URL=https://track.prefill.here scripts/smoke.sh
```

The smoke script creates a throwaway `smoke-*@example.com` account. It exercises
signup, every major page, CRUD across tasks/projects/habits/library/ideas/
notes/boards/journal, live autosave APIs, media upload and login.
