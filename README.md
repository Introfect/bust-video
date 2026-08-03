# Bust Video

Personal browser video editor (Rust API + React + FFmpeg worker).

See `docs/superpowers/specs/2026-08-03-bust-video-design.md`.

## Prerequisites

- Docker (for Postgres + MinIO)
- Rust toolchain
- Node.js 20+

## Infrastructure

```bash
docker compose -f infra/docker-compose.yml up -d
```

## API

```bash
# From repo root (loads .env)
cargo run -p api
```

API listens on `http://127.0.0.1:8080`.

## Worker

The probe worker needs `ffprobe` and `ffmpeg`. If they are not on your PATH, use the bundled static build:

```bash
export FFPROBE_BIN="$(pwd)/.tools/ffmpeg-master-latest-linux64-gpl/bin/ffprobe"
export FFMPEG_BIN="$(pwd)/.tools/ffmpeg-master-latest-linux64-gpl/bin/ffmpeg"
cargo run -p worker
```

## Web app

```bash
cd apps/web
npm install
npm run dev
```

The dev server runs at `http://localhost:5173` and talks to the API at `http://127.0.0.1:8080` (configured via `apps/web/.env` as `VITE_API_URL`).

### Manual E2E checklist

1. Start infrastructure, API, and worker (see above).
2. Start the web app (`npm run dev` in `apps/web`).
3. Register a new account.
4. Create a project.
5. Upload `testdata/sample.mp4` (generate with ffmpeg if missing — see plan doc).
6. Wait until media status is `ready` and the thumbnail appears (polls every 2s).

## Phase 1 smoke test

With infrastructure, API, and worker running:

```bash
chmod +x scripts/smoke-phase1.sh
./scripts/smoke-phase1.sh
```

The script registers a unique account, creates a project, uploads `testdata/sample.mp4`, and polls until media status is `ready` (60s timeout). Expect exit code 0.

Optional env vars: `API_URL`, `SAMPLE`, `POLL_TIMEOUT`, `POLL_INTERVAL`.

## Test fixture

Generate a short H.264 sample:

```bash
mkdir -p testdata
ffmpeg -f lavfi -i testsrc=size=320x240:rate=30 -f lavfi -i sine=frequency=1000:sample_rate=44100 \
  -t 2 -c:v libx264 -pix_fmt yuv420p -c:a aac testdata/sample.mp4 -y
```
