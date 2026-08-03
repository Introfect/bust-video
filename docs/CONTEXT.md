# Bust Video — agent context

Orientation for coding agents. Prefer this file + the design/plan docs over chat history.

**GitHub:** https://github.com/Introfect/bust-video  
**Local path:** `/home/aayushman/personal/projects/bust-video`  
**Remote:** `origin` → `git@github-personal:Introfect/bust-video.git` (personal SSH)

## Product

**Bust Video** — personal browser NLE (Approach 2: media-first).

- **In Phase 1 (shipped):** email/password auth, project CRUD, chunked upload → MinIO, FFmpeg probe worker (duration/thumb), React media UI, smoke script.
- **Not yet:** timeline, WebCodecs preview, effects UI, export, script AI, multiplayer, billing.

Design: `docs/superpowers/specs/2026-08-03-bust-video-design.md`  
Phase 1 plan (complete): `docs/superpowers/plans/2026-08-03-bust-video-phase1-skeleton-media.md`

## Stack

| Layer | Tech |
|-------|------|
| Web | React + TypeScript + Vite (`apps/web`) |
| API | Rust Axum + SQLx Postgres (`apps/api`) |
| Worker | Rust + FFmpeg CLI (`apps/worker`) — never called from API |
| Object storage | MinIO (S3 API), bucket `bust-video` |
| Project doc | `crates/project-model` (camelCase JSON) |

## Hard rules

- API **never** shells out to FFmpeg — enqueue `jobs` only.
- Owner-scoped queries; foreign resources → **404**.
- Effect type ids reserved: `opacity`, `brightness_contrast`, `blur` (schema stubs only until effects phase).
- Personal/learning: no OAuth, no credits, no multiplayer.

## Run locally

See root `README.md`. Defaults: Postgres `bust:bust@localhost:5432/bust_video`, MinIO `minioadmin` / ports 9000–9001, API `:8080`, Vite `:5173`.

Smoke: `./scripts/smoke-phase1.sh` (needs running API + worker + compose).

## Where to change what

| Concern | Location |
|---------|----------|
| Auth / JWT | `apps/api/src/auth/` |
| Projects | `apps/api/src/projects/` |
| Uploads / media list / thumb proxy | `apps/api/src/uploads/` |
| Job status HTTP | `apps/api/src/jobs/` |
| MinIO client | `apps/api/src/storage.rs` |
| Probe / claim loop | `apps/worker/src/` |
| Project JSON schema | `crates/project-model/` |
| Web API client + upload | `apps/web/src/api.ts` |
| Web pages | `apps/web/src/pages/` |

## Next phase hint

Phase 2: timeline ops + WebCodecs/canvas preview; keep `project-model` as the contract; still no export/AI unless scoped.
