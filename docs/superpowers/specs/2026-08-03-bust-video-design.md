# Bust Video — design (Approach 2: media-first)

**Status (2026-08-03):** Phase 1 (skeleton + media) **implemented and merged**. Phases 2–7 (timeline → script AI) remain. Agent orientation: `docs/CONTEXT.md`.

## Goal

Build **Bust Video**: a personal/learning browser video editor: import footage, assemble a light-polish timeline, preview in the browser (WebCodecs + canvas), export MP4 via a Rust FFmpeg worker. Include a thin **script/shot-list AI helper** and a **stub effects stack** so effects can grow later without a rewrite.

Inspired by Invideo’s product shape only at the “assistant helps you plan” layer — **not** multi-agent generation, model routing, or credits.

## Decisions (locked)

| Topic | Choice |
|--------|--------|
| Product | Classic NLE core + narrow AI (script helper only) |
| Delivery | Browser-only (upload to server) |
| Editing surface | Light polish (see scope) |
| Preview | WebCodecs + canvas first; WASM for waveforms / effect helpers |
| Backend | Thin Axum API + separate FFmpeg worker |
| Effects v1 | Opacity, brightness/contrast, blur via ordered clip `effects[]` |
| Audience | Personal / learning — simple auth, cost control |
| Explicit non-goals | Agents, gen-video, multiplayer, billing, node compositor, effect keyframes |

## Scope — v1 editing

**In:**
- Multi-track video + audio
- Trim / split / move clips
- Fade / crossfade transitions
- Simple titles (text overlays)
- Volume (including basic gain keyframes), mute / unlink audio
- Crop / scale / position transform
- Effects stack: opacity, brightness/contrast, blur
- Script AI panel → writes `project.script` (prompt, draft, shot list); user places content on the timeline manually
- Async export to MP4 with job progress

**Out:**
- Multi-agent film crew / Magic-Box auto-edit
- AI-generated B-roll or stock marketplace
- Nested sequences, color grading suite, effects marketplace
- Realtime collab, SaaS quotas/billing
- Frame-accurate ProRes/RAW pipelines, GPU encode farm
- Server-side realtime streaming preview

## Architecture

```
Browser                         Cloud (personal deploy / docker-compose)
─────────────────────────       ─────────────────────────────────────
React editor (Vite/TS)          Axum API  — auth, projects, uploads,
  media bin · timeline            script AI proxy, job status
  preview (WebCodecs+canvas)    Postgres — users, project rows
  script panel                  MinIO/S3 — originals, proxies, exports
  media-wasm (waveforms,        Worker — FFmpeg probe / optional proxy
    effect apply helpers)         ladder / final export filtergraph
```

**Contracts:**
- `project-model` JSON is the source of truth for the edit.
- `effects` registry is shared: preview adapters (WASM/JS) and export adapters (FFmpeg) implement the same types.
- API never shells out to FFmpeg; it only enqueues jobs the worker claims.

## Project document (conceptual)

```text
{
  version: 1,
  settings: { width, height, fps, sampleRate },
  media: [ { id, kind, storageKey, duration, proxies[] } ],
  tracks: [
    {
      id, type: "video" | "audio",
      clips: [{
        id, mediaId, in, out, start,
        transform: { x, y, scale, crop },
        audio: { gain, muted, gainKeyframes? },
        effects: [{ id, type, enabled, params }]
      }]
    }
  ],
  transitions: [{ type: "fade" | "crossfade", ... }],
  titles: [{ text, style, start, duration }],
  script: { prompt, draft, shotList: [] }
}
```

Unknown effect `type` values are **skipped with a warning** and must not corrupt the document.

## Media pipeline

1. **Upload** — chunked, resumable; object stored in MinIO; incomplete uploads GC’d.
2. **Probe** — worker records duration, streams, thumbnail.
3. **Optional proxy** — lower-res H.264 ladder when WebCodecs cannot decode the original (or for heavy files).
4. **Edit** — React mutates project JSON; persisted via API.
5. **Preview** — WebCodecs decode + canvas composite (transform + effects). Fallback: play proxy in `<video>` with reduced fidelity messaging.
6. **Export** — worker builds FFmpeg filtergraph from the same effect registry → MP4 in MinIO; client polls job status.

**v1 limits (cost):** short projects (rough guide ≤10–15 minutes, few GB), H.264/AAC primary.

## Effects stub

- Ordered `effects[]` on each clip.
- Registry maps `type` → preview applicator + FFmpeg filter fragment.
- v1 type ids: `opacity`, `brightness_contrast`, `blur` (params: opacity 0–1; brightness/contrast floats; blur radius px).
- No node graph; no keyframed effect params in v1 (audio gain keyframes remain separate).

## Script AI

- Single API route proxies to an LLM with a fixed system prompt (“script + shot list for an editor”).
- Requires an API key in env (`LLM_API_KEY`); if unset, the panel shows “AI unavailable” and the rest of the editor works.
- Result stored only under `project.script`.
- Failures (timeout, rate limit) leave the last draft intact and never block timeline editing.

## Repo layout

```text
apps/
  web/           React + TypeScript editor
  api/           Axum HTTP API
  worker/        FFmpeg job runner
crates/
  project-model/ Shared schema + versioning
  effects/       Registry + param types
  media-wasm/    Waveforms / effect helpers → WASM
  common/        Errors, IDs, config helpers
infra/           docker-compose: Postgres, MinIO, api, worker
```

## Auth & ops

- Email + password auth (no magic link / OAuth in v1 — fewer moving parts for a personal deploy).
- Single-tenant-friendly deploy via docker-compose.
- No billing, seats, or credit meters.

## Delivery phases (same spec, staged build)

1. **Skeleton** — monorepo, compose, auth, empty project CRUD — **done (Phase 1)**  
2. **Media** — upload, probe, media bin — **done (Phase 1)**  
3. **Timeline + WebCodecs preview** — trim/split/move, multi-track — *next*  
4. **Polish** — fades, titles, transform, audio gain  
5. **Effects registry** — opacity / brightness_contrast / blur (preview + export)  
6. **Export worker** — golden MP4 path  
7. **Script AI panel** — last; optional if no LLM key

## Error handling

| Area | Behavior |
|------|----------|
| Upload | Retry failed chunks; resume; GC incomplete |
| Jobs | `queued → running → succeeded \| failed`; store stderr snippet; retry export |
| Preview | Unsupported codec → proxy if present, else explicit “transcode needed” |
| Effects | Unknown type skipped + warning |
| Script AI | Non-blocking; keep last draft |

## Testing

- **project-model:** JSON round-trip + schema version bumps.
- **effects:** parse/registry tests; FFmpeg filtergraph snapshots for the three v1 effects.
- **API:** upload + project CRUD against compose.
- **Worker:** one golden short H.264 export (fade + opacity).
- **Web:** timeline ops unit tests; WebCodecs preview mostly manual in v1.

## Success criteria

1. Upload an H.264 clip, place it on a timeline, scrub via WebCodecs preview.
2. Apply opacity / brightness-contrast / blur and see them in preview.
3. Export an MP4 that roughly matches the preview (same stack).
4. Generate a script/shot list into the project without mutating the timeline.
5. Run the stack locally with docker-compose.

## Follow-ups (explicitly later)

- Richer effect set and optional effect keyframes
- Auto-captions / silence detection
- Stronger WASM encode experiments
- Optional desktop shell (Tauri) reusing `project-model` + `effects`
