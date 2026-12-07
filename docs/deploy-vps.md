# Deploying prefill-track on the VPS

Production runs at <https://track.prefill.here> on the Racknerd VPS that already
serves `code.prefill.here`. The track stack is separate from the code stack; the
only shared pieces are the Caddy container and its Docker network.

> **Keep the app service named `track-app`.** This stack joins
> `prefill-code-prod_default`, where the code stack already has a service named
> `app`. Naming this service `app` registers a second `app` DNS alias on that
> network, and Caddy's `code.prefill.here` site (`reverse_proxy app:3000`) then
> round-robins between the code and track apps, so `code.prefill.here`
> intermittently serves the track app. Caddy must reach this stack through the
> `track` alias (`reverse_proxy track:3000`); never add an `app` alias. Any new
> service joining this network also needs a unique name (e.g.
> `track-postgres`, not `postgres`).

## Layout on the server

| Path | Purpose |
| --- | --- |
| `/opt/prefill-track` | This repository |
| `/opt/prefill-track/.env` | Production secrets, mode `600`, never committed |
| `/opt/prefill-code/Caddyfile` | Caddy config shared with the code app |

The compose stack creates `prefill-track-prod_postgres-data` and
`prefill-track-prod_uploads` volumes. Production uses the same Cloudflare R2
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

Set at least:

```dotenv
POSTGRES_PASSWORD=<random hex>
DATABASE_URL=postgres://prefill:<same password>@track-postgres:5432/prefill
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

It keeps 14 days of compressed dumps in `/root/backups`.

## Verify

```bash
BASE_URL=https://track.prefill.here scripts/smoke.sh
```

The smoke script creates a throwaway `smoke-*@example.com` account. It exercises
signup, every major page, CRUD across tasks/projects/habits/library/ideas/
notes/boards/journal, live autosave APIs, media upload and login.
