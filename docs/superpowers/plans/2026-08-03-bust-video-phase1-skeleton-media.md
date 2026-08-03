# Bust Video Phase 1 — Skeleton + Media Implementation Plan

> **Status:** **COMPLETE** (2026-08-03) — merged to `master`. Follow-on: Phase 2 timeline + WebCodecs plan (not written yet). See `docs/CONTEXT.md`.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. **Do not re-execute this plan** unless explicitly asked to rebuild Phase 1.

**Goal:** Stand up the **Bust Video** monorepo: personal auth, project CRUD, chunked media upload to MinIO, and an FFmpeg probe worker so a logged-in user can create a project, upload an H.264 clip, and see duration/thumbnail metadata.

**Architecture:** React (Vite) talks to an Axum API. API owns auth, projects, upload sessions, and job rows in Postgres. A separate worker polls jobs with `FOR UPDATE SKIP LOCKED`, probes media with FFmpeg, and writes metadata back. Objects live in MinIO. No timeline/preview/export/AI in this plan.

**Tech Stack:** Rust 1.78+ (edition 2021), Axum 0.8, SQLx 0.8 (Postgres), tokio, serde/json, aws-sdk-s3 (MinIO), jsonwebtoken, argon2, FFmpeg CLI, React 19 + TypeScript + Vite, docker-compose.

**Spec:** `docs/superpowers/specs/2026-08-03-bust-video-design.md`  
**Later plans (not this file):** Phase 2 timeline + WebCodecs · Phase 3 polish · Phase 4 effects · Phase 5 export · Phase 6 script AI

## Global Constraints

- Browser-only personal/learning deploy via docker-compose
- Email + password auth only (no OAuth / magic link)
- API never shells out to FFmpeg — enqueue jobs only
- H.264/AAC primary; short clips OK for v1
- Effect type ids reserved for later: `opacity`, `brightness_contrast`, `blur`
- Script AI deferred — do not add LLM routes in this plan
- Prefer small focused files; shared types live in `crates/project-model`

---

## File map (create in this plan)

```text
Cargo.toml                          workspace root
apps/api/Cargo.toml                 Axum binary
apps/api/src/main.rs
apps/api/src/config.rs
apps/api/src/error.rs
apps/api/src/db.rs
apps/api/src/auth/{mod,handlers,jwt,password}.rs
apps/api/src/projects/{mod,handlers}.rs
apps/api/src/uploads/{mod,handlers}.rs
apps/api/src/jobs/{mod,handlers}.rs
apps/api/migrations/*.sql
apps/worker/Cargo.toml
apps/worker/src/main.rs
apps/worker/src/probe.rs
crates/common/src/lib.rs
crates/project-model/src/lib.rs
apps/web/package.json
apps/web/src/{main,App,api,auth,pages/*}.tsx
infra/docker-compose.yml
infra/.env.example
README.md
```

---

### Task 1: Workspace + docker-compose skeleton

**Files:**
- Create: `Cargo.toml`, `apps/api/Cargo.toml`, `apps/worker/Cargo.toml`, `crates/common/src/lib.rs`, `crates/project-model/src/lib.rs`, `crates/common/Cargo.toml`, `crates/project-model/Cargo.toml`, `infra/docker-compose.yml`, `infra/.env.example`, `README.md`
- Modify: `.gitignore` (ensure `node_modules/`, `target/`, `.env` ignored)

**Interfaces:**
- Produces: Cargo workspace members `apps/api`, `apps/worker`, `crates/common`, `crates/project-model`; compose services `postgres` (5432), `minio` (9000/9001)

- [ ] **Step 1: Create workspace Cargo.toml**

```toml
[workspace]
resolver = "2"
members = [
  "apps/api",
  "apps/worker",
  "crates/common",
  "crates/project-model",
]
```

- [ ] **Step 2: Stub crate manifests and `lib.rs` files**

`crates/common/Cargo.toml`:

```toml
[package]
name = "common"
version = "0.1.0"
edition = "2021"
```

`crates/common/src/lib.rs`:

```rust
pub fn workspace_ok() -> bool { true }
```

`crates/project-model/Cargo.toml`:

```toml
[package]
name = "project-model"
version = "0.1.0"
edition = "2021"

[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

`crates/project-model/src/lib.rs`:

```rust
pub const SCHEMA_VERSION: u32 = 1;
```

Stub `apps/api` and `apps/worker` with a `main` that prints `ok` and exits 0 (deps filled in later tasks).

- [ ] **Step 3: Write docker-compose**

`infra/docker-compose.yml`:

```yaml
services:
  postgres:
    image: postgres:16-alpine
    environment:
      POSTGRES_USER: bust
      POSTGRES_PASSWORD: bust
      POSTGRES_DB: bust_video
    ports: ["5432:5432"]
    volumes: ["pgdata:/var/lib/postgresql/data"]
  minio:
    image: minio/minio:latest
    command: server /data --console-address ":9001"
    environment:
      MINIO_ROOT_USER: minioadmin
      MINIO_ROOT_PASSWORD: minioadmin
    ports: ["9000:9000", "9001:9001"]
    volumes: ["miniodata:/data"]
volumes:
  pgdata:
  miniodata:
```

`infra/.env.example`:

```env
DATABASE_URL=postgres://bust:bust@localhost:5432/bust_video
JWT_SECRET=dev-secret-change-me
S3_ENDPOINT=http://localhost:9000
S3_REGION=us-east-1
S3_ACCESS_KEY=minioadmin
S3_SECRET_KEY=minioadmin
S3_BUCKET=bust-video
API_BIND=0.0.0.0:8080
```

- [ ] **Step 4: Boot infra and verify**

```bash
docker compose -f infra/docker-compose.yml up -d
cargo check
```

Expected: containers healthy; `cargo check` succeeds.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml apps crates infra README.md .gitignore
git commit -m "chore: scaffold Cargo workspace and local infra"
```

---

### Task 2: `project-model` empty project document

**Files:**
- Create: `crates/project-model/src/lib.rs` (expand), `crates/project-model/tests/roundtrip.rs`
- Modify: `crates/project-model/Cargo.toml` (add `uuid` with serde feature if needed)

**Interfaces:**
- Produces:
  - `Project { version: u32, settings: ProjectSettings, media: Vec<MediaAsset>, tracks: Vec<Track>, transitions: Vec<Transition>, titles: Vec<Title>, script: ScriptDoc }`
  - `Project::empty(width, height, fps) -> Project`
  - `MediaAsset { id: String, kind: MediaKind, storage_key: String, duration_secs: Option<f64>, proxies: Vec<ProxyRef> }`
  - serde JSON field names: `camelCase` via `#[serde(rename_all = "camelCase")]`

- [ ] **Step 1: Write failing round-trip test**

`crates/project-model/tests/roundtrip.rs`:

```rust
use project_model::Project;

#[test]
fn empty_project_roundtrips_json() {
    let p = Project::empty(1920, 1080, 30.0);
    let json = serde_json::to_string(&p).unwrap();
    let back: Project = serde_json::from_str(&json).unwrap();
    assert_eq!(back.version, 1);
    assert_eq!(back.settings.width, 1920);
    assert_eq!(back.settings.height, 1080);
    assert!((back.settings.fps - 30.0).abs() < f64::EPSILON);
    assert!(back.media.is_empty());
    assert!(back.tracks.is_empty());
    assert!(back.script.draft.is_empty());
}
```

- [ ] **Step 2: Run test — expect FAIL**

```bash
cargo test -p project-model --test roundtrip
```

Expected: FAIL (`Project` / `empty` missing)

- [ ] **Step 3: Implement minimal types**

Implement `Project`, `ProjectSettings`, empty `MediaAsset`/`Track`/`Transition`/`Title`/`ScriptDoc` stubs (tracks/clips can be empty enums/structs for now — full timeline shapes land in Phase 2). Include `effects: Vec<EffectInstance>` on a placeholder `Clip` type even if unused, with `EffectInstance { id, type_id: String, enabled: bool, params: serde_json::Value }` so the schema is reserved.

- [ ] **Step 4: Run test — expect PASS**

```bash
cargo test -p project-model
```

- [ ] **Step 5: Commit**

```bash
git add crates/project-model
git commit -m "feat: add project-model empty document round-trip"
```

---

### Task 3: API config, errors, DB migrations, health

**Files:**
- Create: `apps/api/src/{main,config,error,db,routes}.rs`, `apps/api/migrations/001_init.sql`
- Modify: `apps/api/Cargo.toml` (axum, tokio, sqlx, serde, tower-http, tracing, dotenvy, common, project-model)

**Interfaces:**
- Produces: `AppState { pool: PgPool, config: Config }`, `GET /health -> { "status": "ok" }`, migrations creating tables listed below

**Migration tables (`001_init.sql`):**

```sql
CREATE TABLE users (
  id UUID PRIMARY KEY,
  email TEXT NOT NULL UNIQUE,
  password_hash TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE projects (
  id UUID PRIMARY KEY,
  owner_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  document JSONB NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE media_objects (
  id UUID PRIMARY KEY,
  project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  storage_key TEXT NOT NULL,
  original_filename TEXT NOT NULL,
  content_type TEXT,
  size_bytes BIGINT,
  duration_secs DOUBLE PRECISION,
  width INT,
  height INT,
  thumbnail_key TEXT,
  status TEXT NOT NULL DEFAULT 'uploading',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE upload_sessions (
  id UUID PRIMARY KEY,
  media_id UUID NOT NULL REFERENCES media_objects(id) ON DELETE CASCADE,
  project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  owner_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  total_size BIGINT NOT NULL,
  chunk_size INT NOT NULL,
  received_bytes BIGINT NOT NULL DEFAULT 0,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE jobs (
  id UUID PRIMARY KEY,
  kind TEXT NOT NULL,
  media_id UUID REFERENCES media_objects(id) ON DELETE CASCADE,
  project_id UUID REFERENCES projects(id) ON DELETE CASCADE,
  status TEXT NOT NULL DEFAULT 'queued',
  attempts INT NOT NULL DEFAULT 0,
  error_snippet TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX jobs_claim_idx ON jobs (status, created_at) WHERE status = 'queued';
```

- [ ] **Step 1: Write failing health test (or manual curl checklist in README if no test harness yet)**

Prefer a small `apps/api/tests/health.rs` using `axum::body` + `oneshot` after building the router with a test pool — if SQLx test DB is heavy, use:

```bash
# after server runs
curl -s http://127.0.0.1:8080/health
```

Expected eventually: `{"status":"ok"}`

- [ ] **Step 2: Implement Config from env, sqlx migrate on boot, `/health` route**

- [ ] **Step 3: Run migrate + health**

```bash
export $(grep -v '^#' infra/.env.example | xargs)
# create .env from example for local use
cargo run -p api
# other terminal:
curl -s http://127.0.0.1:8080/health
```

Expected: migrate OK, health returns ok.

- [ ] **Step 4: Commit**

```bash
git add apps/api
git commit -m "feat: api health endpoint and initial migrations"
```

---

### Task 4: Register + login (JWT)

**Files:**
- Create: `apps/api/src/auth/{mod.rs,handlers.rs,jwt.rs,password.rs}`
- Modify: `apps/api/src/routes.rs`, `apps/api/Cargo.toml` (argon2, jsonwebtoken, uuid)

**Interfaces:**
- Produces:
  - `POST /auth/register` body `{ "email", "password" }` → `{ "token", "userId", "email" }`
  - `POST /auth/login` same body → same response
  - `AuthUser` extractor from `Authorization: Bearer <jwt>`
  - Password min length 8; email normalized lowercase trim

- [ ] **Step 1: Write failing integration test script (document as curl)**

```bash
curl -s -X POST http://127.0.0.1:8080/auth/register \
  -H 'content-type: application/json' \
  -d '{"email":"a@example.com","password":"password1"}'
```

Expected eventually: 200 + token JSON. Duplicate register → 409.

- [ ] **Step 2: Implement argon2 hash + JWT HS256 (24h) + handlers**

- [ ] **Step 3: Verify register, login, bad password 401**

```bash
curl -s -X POST http://127.0.0.1:8080/auth/login \
  -H 'content-type: application/json' \
  -d '{"email":"a@example.com","password":"wrong"}'
```

Expected: 401

- [ ] **Step 4: Commit**

```bash
git add apps/api/src/auth apps/api/src/routes.rs apps/api/Cargo.toml
git commit -m "feat: email/password auth with JWT"
```

---

### Task 5: Project CRUD

**Files:**
- Create: `apps/api/src/projects/{mod.rs,handlers.rs}`
- Modify: `apps/api/src/routes.rs`

**Interfaces:**
- Produces (all require Bearer token):
  - `POST /projects` `{ "title" }` → project row with `Project::empty(1920,1080,30)` document
  - `GET /projects` → list owned projects `{ id, title, updatedAt }[]`
  - `GET /projects/:id` → full `{ id, title, document, ... }`
  - `PUT /projects/:id` `{ "title"?, "document"? }` → update `updated_at`
  - `DELETE /projects/:id`
  - Foreign project → 404 (do not leak existence across users beyond 404)

- [ ] **Step 1: Manual failing curls (404 before impl)**

- [ ] **Step 2: Implement handlers using `project_model::Project`**

- [ ] **Step 3: Verify create → get → put document → list → delete**

- [ ] **Step 4: Commit**

```bash
git add apps/api/src/projects
git commit -m "feat: project CRUD with project-model documents"
```

---

### Task 6: MinIO client + bucket ensure

**Files:**
- Create: `apps/api/src/storage.rs`
- Modify: `apps/api/src/main.rs`, `apps/api/src/config.rs`, `apps/api/Cargo.toml` (aws-sdk-s3, aws-config)

**Interfaces:**
- Produces: `Storage { client: aws_sdk_s3::Client, bucket: String }` with:
  - `ensure_bucket(&self) -> Result<()>`
  - `put_object(&self, key: &str, bytes: Bytes, content_type: &str) -> Result<()>`
  - `get_object(&self, key: &str) -> Result<Vec<u8>>` (worker may duplicate later)
- Path keys: `projects/{project_id}/media/{media_id}/original` and `.../thumb.jpg`

- [ ] **Step 1: On API boot, ensure bucket exists (create if missing)**

- [ ] **Step 2: Smoke-test put/get with a tiny object via a temporary `#[tokio::test]` or a `cargo run` debug path — remove debug path before commit

- [ ] **Step 3: Commit**

```bash
git add apps/api/src/storage.rs apps/api/src/main.rs apps/api/src/config.rs
git commit -m "feat: MinIO storage client and bucket bootstrap"
```

---

### Task 7: Chunked upload + enqueue probe job

**Files:**
- Create: `apps/api/src/uploads/{mod.rs,handlers.rs}`, `apps/api/src/jobs/{mod.rs,handlers.rs}`
- Modify: `apps/api/src/routes.rs`

**Interfaces:**
- Produces:
  - `POST /projects/:id/uploads` `{ "filename", "contentType", "totalSize", "chunkSize" }` → `{ uploadId, mediaId, chunkSize }`
    - Creates `media_objects` (`status=uploading`) + `upload_sessions`
  - `PUT /uploads/:uploadId/chunks/:index` raw body bytes → updates `received_bytes`
  - `POST /uploads/:uploadId/complete` → concatenates chunks from staging keys OR streams assemble into final `original` key; sets media `status=processing`; inserts `jobs` row `kind=probe`, `status=queued`
  - Staging keys: `uploads/{uploadId}/{index}`
  - `GET /projects/:id/media` → media list including status/duration/thumbnailKey
  - `GET /jobs/:id` → `{ id, kind, status, errorSnippet }`

**Chunk rules:** `chunkSize` default 5_242_880 (5 MiB); reject `totalSize` > 2_147_483_648 (2 GiB) for v1; require `Content-Length` on chunk PUT.

- [ ] **Step 1: Implement upload session create + single-chunk happy path manually with curl + a small mp4 fixture**

Place a short H.264 file at `testdata/sample.mp4` (generate with ffmpeg):

```bash
ffmpeg -f lavfi -i testsrc=size=320x240:rate=30 -f lavfi -i sine=frequency=1000:sample_rate=44100 \
  -t 2 -c:v libx264 -pix_fmt yuv420p -c:a aac testdata/sample.mp4 -y
```

- [ ] **Step 2: Implement handlers + job insert on complete**

- [ ] **Step 3: Verify media row `processing` and job `queued`**

- [ ] **Step 4: Commit**

```bash
git add apps/api/src/uploads apps/api/src/jobs testdata/sample.mp4
git commit -m "feat: chunked upload and probe job enqueue"
```

---

### Task 8: Worker probe with FFmpeg

**Files:**
- Create: `apps/worker/src/main.rs`, `apps/worker/src/probe.rs`, `apps/worker/src/storage.rs`, `apps/worker/src/config.rs`
- Modify: `apps/worker/Cargo.toml`

**Interfaces:**
- Produces loop every 1s:
  1. `BEGIN; SELECT id FROM jobs WHERE status='queued' ORDER BY created_at FOR UPDATE SKIP LOCKED LIMIT 1;`
  2. Set `status=running`, `attempts+1`, commit
  3. Download original from MinIO to temp file
  4. Run `ffprobe -v quiet -print_format json -show_format -show_streams`
  5. Parse duration / video width / height
  6. `ffmpeg -y -ss 00:00:00 -i input -frames:v 1 -q:v 3 thumb.jpg`
  7. Upload thumb; update `media_objects` (`duration_secs`, `width`, `height`, `thumbnail_key`, `status=ready`)
  8. Set job `succeeded` (on error: `failed` + `error_snippet` truncated to 2k chars)
- Also append a `MediaAsset` into `projects.document.media` JSON (read-modify-write) matching `project_model` shape

- [ ] **Step 1: Implement claim SQL + probe parsing unit test with a fixture JSON from ffprobe**

```rust
#[test]
fn parses_ffprobe_duration() {
    let sample = r#"{"format":{"duration":"2.000000"},"streams":[{"codec_type":"video","width":320,"height":240}]}"#;
    let meta = probe::parse_ffprobe_json(sample).unwrap();
    assert!((meta.duration_secs - 2.0).abs() < 0.01);
    assert_eq!(meta.width, Some(320));
}
```

- [ ] **Step 2: Run unit test FAIL then implement `parse_ffprobe_json`**

- [ ] **Step 3: Run worker against queued job from Task 7; expect media `ready`**

```bash
cargo run -p worker
psql "$DATABASE_URL" -c "select status, duration_secs from media_objects;"
```

Expected: `ready`, duration ≈ 2

- [ ] **Step 4: Commit**

```bash
git add apps/worker
git commit -m "feat: ffmpeg probe worker with job claiming"
```

---

### Task 9: Web app — auth, projects, upload

**Files:**
- Create: `apps/web/package.json`, `apps/web/vite.config.ts`, `apps/web/tsconfig.json`, `apps/web/index.html`, `apps/web/src/main.tsx`, `apps/web/src/App.tsx`, `apps/web/src/api.ts`, `apps/web/src/auth.tsx`, `apps/web/src/pages/LoginPage.tsx`, `apps/web/src/pages/ProjectsPage.tsx`, `apps/web/src/pages/ProjectPage.tsx`
- Modify: `README.md` with `npm install && npm run dev` instructions

**Interfaces:**
- Produces UI:
  - Login / Register forms storing JWT in `localStorage`
  - Projects list + create
  - Project page: title, upload file input (chunked via `api.ts`), media list polling every 2s until `ready`, show duration + thumbnail URL via `GET /media/:id/thumbnail` (add signed redirect or API proxy stream in api if not present — prefer `GET /projects/:pid/media/:mid/thumbnail` auth-gated proxy)

- [ ] **Step 1: Scaffold Vite React-TS app under `apps/web`**

```bash
cd apps/web && npm create vite@latest . -- --template react-ts
```

(If directory non-empty, create files manually matching Vite template.)

- [ ] **Step 2: Implement `api.ts` client with Bearer header + chunked upload helper**

```ts
export async function uploadFile(
  token: string,
  projectId: string,
  file: File,
  chunkSize = 5 * 1024 * 1024,
): Promise<{ mediaId: string }> {
  // POST uploads → loop PUT chunks → POST complete
}
```

- [ ] **Step 3: Wire pages; `VITE_API_URL=http://127.0.0.1:8080`**

- [ ] **Step 4: Manual E2E checklist**

1. Register  
2. Create project  
3. Upload `testdata/sample.mp4`  
4. Wait until status `ready` and thumbnail visible  

- [ ] **Step 5: Add thumbnail proxy route on API if missing, then commit**

```bash
git add apps/web apps/api
git commit -m "feat: web auth, projects, and chunked upload UI"
```

---

### Task 10: Phase 1 README + smoke script

**Files:**
- Create: `scripts/smoke-phase1.sh`
- Modify: `README.md`

- [ ] **Step 1: Write smoke script** that starts nothing (assumes compose + api + worker running), registers unique email, creates project, uploads sample, polls media until `ready` or 60s timeout

- [ ] **Step 2: Run smoke script — expect exit 0**

- [ ] **Step 3: Commit**

```bash
git add scripts/smoke-phase1.sh README.md
git commit -m "chore: add phase 1 smoke script and README"
```

---

## Phase 1 done when

- [x] Spec success criteria partially met: upload H.264 + metadata (timeline/preview deferred)
- [x] docker-compose up → api + worker + web work locally
- [x] `scripts/smoke-phase1.sh` passes
- [x] No timeline, WebCodecs, effects UI, export, or LLM code merged

## Known follow-ups (parked, non-blocking)

- Chunk `received_bytes` not idempotent on re-PUT of the same index
- Concurrent double-`complete` race while status is still `uploading`
- Worker crash can leave jobs `running`; blocking FFmpeg on async runtime
- Staging object GC after assemble

## Next plan (preview)

`docs/superpowers/plans/2026-08-03-bust-video-phase2-timeline-preview.md` — tracks/clips ops, WebCodecs preview canvas, WASM waveform crate stub (**not written yet**).
