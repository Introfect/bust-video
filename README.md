# Bust Video

Personal/learning **browser video editor**: Rust (Axum) API + FFmpeg worker + React (Vite) UI.

**Repo:** https://github.com/aayushman-epyc/bust-video *(private)*

**Status:** Phase 1 (skeleton + media) complete on `master` — auth, projects, chunked upload, probe/thumbnail, web UI, smoke script. Timeline / WebCodecs / effects / export / script AI are next.

## Docs (agents & humans)

| Doc | Purpose |
|-----|---------|
| [`docs/CONTEXT.md`](docs/CONTEXT.md) | Short agent orientation — stack, layout, how to run |
| [`docs/superpowers/specs/2026-08-03-bust-video-design.md`](docs/superpowers/specs/2026-08-03-bust-video-design.md) | Product design (Approach 2: media-first) |
| [`docs/superpowers/plans/2026-08-03-bust-video-phase1-skeleton-media.md`](docs/superpowers/plans/2026-08-03-bust-video-phase1-skeleton-media.md) | Phase 1 implementation plan (**done**) |
| [`infra/.env.example`](infra/.env.example) | Local env template |

## Prerequisites

- Docker (Postgres + MinIO)
- Rust toolchain (`rustup`)
- Node.js 20+
- `ffmpeg` / `ffprobe` on `PATH`, or a static build under `.tools/` (gitignored)

## Quick start

```bash
# 1) Infra
cp infra/.env.example .env   # optional; defaults match compose
docker compose -f infra/docker-compose.yml up -d

# 2) API (from repo root)
cargo run -p api
# listens on http://127.0.0.1:8080

# 3) Worker (separate terminal)
# if ffmpeg not on PATH:
export FFPROBE_BIN="$(pwd)/.tools/ffmpeg-master-latest-linux64-gpl/bin/ffprobe"
export FFMPEG_BIN="$(pwd)/.tools/ffmpeg-master-latest-linux64-gpl/bin/ffmpeg"
cargo run -p worker

# 4) Web
cd apps/web && npm install && npm run dev
# http://localhost:5173 → API http://127.0.0.1:8080 (CORS enabled for Vite)
```

## Phase 1 smoke test

With compose + API + worker running:

```bash
./scripts/smoke-phase1.sh
```

Registers a unique user, creates a project, uploads `testdata/sample.mp4`, polls until media `ready` (60s). Expect exit 0.

Optional env: `API_URL`, `SAMPLE`, `POLL_TIMEOUT`, `POLL_INTERVAL`, `CHUNK_SIZE`. Needs `curl` and `jq`.

## Manual E2E checklist

1. Start infra, API, worker, web (above).
2. Register → create project → upload `testdata/sample.mp4`.
3. Wait until status `ready` and thumbnail appears.

## Test fixture

```bash
mkdir -p testdata
ffmpeg -f lavfi -i testsrc=size=320x240:rate=30 -f lavfi -i sine=frequency=1000:sample_rate=44100 \
  -t 2 -c:v libx264 -pix_fmt yuv420p -c:a aac testdata/sample.mp4 -y
```

## Layout

```text
apps/api          Axum HTTP API
apps/worker       FFmpeg probe jobs
apps/web          React + Vite editor shell (Phase 1: auth + media bin)
crates/project-model   Shared project JSON
crates/common          Shared helpers
infra/            docker-compose (Postgres, MinIO)
scripts/          smoke-phase1.sh
docs/             design, plans, CONTEXT
```

## Roadmap

1. ~~Skeleton + media~~ **done (Phase 1)**
2. Timeline + WebCodecs preview
3. Polish (fades, titles, transform, gain)
4. Effects registry (`opacity`, `brightness_contrast`, `blur`)
5. Export worker
6. Script AI panel
