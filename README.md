# prefill

A private, multi-user personal workspace: tasks and projects, habits, reading, ideas, notes with wikilinks and whiteboards, an encrypted journal, search, a link graph and activity history. Server-rendered with the [Topcoat](https://topcoat.rs) Rust framework, PostgreSQL, TipTap and a vanilla-JS enhancement layer.

The product is built from the 26 designs in `stitch_prefill_personal_workspace/`. Those designs contain mock data; this application ships no seeded content. A new account starts with empty screens and create/import paths.

## What is in the box

- **Auth** — email/password with Argon2id, database sessions, forgot/reset password (single-use hashed tokens, rate-limited), sign-out of other sessions.
- **Today / Tasks / Inbox / Projects** — focus list, quick capture, triage into task, note or idea, project list and kanban board with sections and areas, plus nested subtasks with their own due dates, priorities and column status.
- **Habits** — weekly grid, per-habit streaks, 20/26-week heatmaps, minute logs and a local focus timer.
- **Library** — books, reading sessions, progress, ratings, reviews and a linked reading note.
- **Ideas, Activity, Weekly review** — an idea shelf with promotion, a factual activity index, and a weekly review assembled from real records.
- **Notes** — vault with folders and tags, TipTap + Markdown source + reading modes, autosave, `[[wikilinks]]`, backlinks, properties, templates, split panes, graph view.
- **Whiteboards** — an infinite-canvas editor with select/pan/shapes/arrows/text/sticky/frames/note links/images, pencil/pen/highlighter strokes, JSON persistence, SVG previews and embeds in notes.
- **Files** — Cloudflare R2 (or any S3 API) uploads with a local-disk fallback, magic-byte content sniffing, authenticated serving and a media library.
- **Journal** — multiple journals, one entry per date, AES-256-GCM encrypted bodies, optional passcode lock, calendar, timeline, on-this-day, streak and mood metadata.
- **Search** — cross-entity search, saved searches, command palette/quick switcher APIs and a graph data API.
- **Settings** — profile, time zone, week start, editor defaults, link behaviour, reading goal, default journal, reminder time, hotkeys, backups, imports and exports.
- **Reminders** — a background worker that sends at most one evening email per user per day through Resend (or logs it).

## Stack

| Part | Choice |
| --- | --- |
| Web framework | Topcoat 0.12 (Rust, server-rendered views, file routing) |
| Database | PostgreSQL 17, SQL migrations in `migrations/` |
| Editor | TipTap with Markdown serialisation; server-side Markdown → sanitised HTML |
| Object storage | Cloudflare R2 / S3 API; local disk in development |
| Email | Resend HTTP API, or log transport |
| Frontend | Vanilla JS bundles built with esbuild (`frontend/`) |
| Runtime | Rust 1.100, Debian slim, non-root container |

## Local development

Requirements: Rust 1.100+, Node 22+, PostgreSQL 17+ (or Docker).

```bash
cp .env.example .env          # set DATABASE_URL and JOURNAL_ENCRYPTION_KEY
cd frontend && npm ci && npm run build && cd ..
cargo run
```

Open <http://localhost:3000>. Create an account; the workspace is empty on purpose.

Run a disposable PostgreSQL for development:

```bash
docker run -d --name prefill-dev-db \
  -e POSTGRES_USER=prefill -e POSTGRES_PASSWORD=prefill -e POSTGRES_DB=prefill \
  -p 5433:5432 postgres:17-alpine
# DATABASE_URL=postgres://prefill:prefill@localhost:5433/prefill
```

Migrations run automatically at boot. `JOURNAL_ENCRYPTION_KEY` must be 64 hex characters; generate one with `openssl rand -hex 32`. Do not change it after writing journal entries — old bodies cannot be decrypted without it.

## Docker

The stack is the app, PostgreSQL and a local S3-compatible object store (LocalStack) for parity with R2.

```bash
cp .env.example .env
# set POSTGRES_PASSWORD and a fresh JOURNAL_ENCRYPTION_KEY; for real mail,
# set EMAIL_TRANSPORT=resend and RESEND_API_KEY
docker compose up -d --build --wait
curl -fsS http://localhost:3000/health
docker compose logs -f app
docker compose down       # add -v to remove the named volumes
```

The app listens on `localhost:3000`. PostgreSQL and the object store are not published for application use; the object store's S3 endpoint is published on `localhost:4566` only for debugging. Data lives in the `postgres-data`, `object-storage-data` and `uploads` named volumes.

To use Cloudflare R2 instead of the local object store, set `R2_ENDPOINT`, `R2_REGION=auto`, `R2_BUCKET`, `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY` in `.env`. The bundled `object-storage` container still starts as a dependency but is not used. The app creates the bucket if it is missing.

For the production VPS stack (`track.prefill.here`), use `docker-compose.prod.yml`; it runs only the app, uses the code stack's shared PostgreSQL (schema `prefill_track`), joins the existing Caddy network and keeps uploads on a named volume. See [docs/deploy-vps.md](docs/deploy-vps.md).

## Configuration

Every variable is listed with a harmless placeholder in `.env.example`.

| Variable | Purpose |
| --- | --- |
| `DATABASE_URL` | PostgreSQL connection string (required) |
| `POSTGRES_PASSWORD` | Password for the bundled PostgreSQL container (dev `docker-compose.yml` only) |
| `JOURNAL_ENCRYPTION_KEY` | 64 hex chars, AES-256-GCM journal key (required) |
| `APP_BASE_URL` | Public origin for email links |
| `SESSION_COOKIE_SECURE` | `true` behind HTTPS |
| `R2_ENDPOINT`, `R2_REGION`, `R2_BUCKET`, `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY` | Object storage |
| `UPLOAD_DIR`, `UPLOAD_MAX_BYTES` | Local fallback and upload limit |
| `EMAIL_TRANSPORT`, `RESEND_API_KEY`, `EMAIL_FROM` | `log` or `resend` |
| `TRUSTED_PROXY` | IP address of a trusted reverse proxy, for forwarded client IPs |

## Error reports

Set `SENTRY_DSN` and panics, failed requests and anything logged at `error` go to Bugsink (or
Sentry). Reports hold no request bodies, headers, cookies, IP addresses or emails.

## Data and privacy

- Every query is scoped by the authenticated `user_id`.
- Journal bodies and rendered HTML are AES-256-GCM encrypted before storage. The activity index stores only date/mood metadata, never body text. Search sees journal dates only.
- Uploaded files are private: the browser loads them through an authenticated route (`/media/:id`), not a public bucket URL.
- Uploads are limited and content is sniffed by magic bytes; SVG/HTML/script types are rejected and attachments are served with `nosniff` + `Content-Security-Policy: sandbox`.
- Sessions and password-reset tokens are stored hashed. Password hashing is Argon2id.
- Backups: `Settings → Data & encryption` exports a ZIP with Markdown notes, board JSON, tasks/projects/library CSV, ideas, decrypted journal Markdown + JSON, and media metadata.

## Imports

Available from Settings:

- **Obsidian** — ZIP of the vault; Markdown notes, folders and basic frontmatter tags/title.
- **Todoist / TickTick** — CSV with task title/content, due date, priority, project/list, labels and completion.
- **StoryGraph** — CSV with title, author, status, pages, rating and review.
- **Day One** — Day One JSON export (or a ZIP containing it). Entries become an encrypted `Day One import` journal.

Imports skip duplicates and duplicate book titles; imported notes are re-indexed so resolved wikilinks connect.

## Project layout

```
src/
  auth.rs          sessions, password hashing, reset tokens, throttle
  crypto.rs        encryption primitives
  db.rs            pool + migrations
  storage.rs       R2/S3 client and local fallback
  email.rs         Resend/log mailer
  services/        board, exports, imports, journal, markdown, notes, quick_add, reminders, search
  views/           layout, shell, auth pages, shared widgets
  web/             one module per feature area (routes + pages)
migrations/        SQL schema, applied at startup
frontend/          app.js, editor.js, build.mjs
static/            CSS, fonts, KaTeX, built bundles
stitch_prefill_personal_workspace/  the source designs
```

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cd frontend && npm run build
```

For a running instance, `BASE_URL=http://localhost:3000 scripts/smoke.sh` drives the full product through curl: signup, every major page, task/project/habit/book/idea/inbox/note/board/journal CRUD, autosave APIs, locking, media upload and login. It creates a throwaway account and prints one line per check.

There is no separate JavaScript test runner; the browser layer is exercised through the routes it calls and the Rust tests around the same services.
