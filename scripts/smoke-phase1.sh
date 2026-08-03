#!/usr/bin/env bash
# Phase 1 smoke test: register → project → upload → poll until ready.
# Assumes docker compose (postgres + minio), API, and worker are already running.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
API_URL="${API_URL:-http://127.0.0.1:8080}"
SAMPLE="${SAMPLE:-$ROOT/testdata/sample.mp4}"
POLL_INTERVAL="${POLL_INTERVAL:-2}"
POLL_TIMEOUT="${POLL_TIMEOUT:-60}"
CHUNK_SIZE="${CHUNK_SIZE:-5242880}"

die() {
  echo "smoke-phase1: $*" >&2
  exit 1
}

command -v curl >/dev/null 2>&1 || die "curl is required"
command -v jq >/dev/null 2>&1 || die "jq is required"

if [[ ! -f "$SAMPLE" ]]; then
  die "sample file not found: $SAMPLE (see README test fixture)"
fi

health_code="$(curl -sf -o /dev/null -w '%{http_code}' "$API_URL/health" || true)"
if [[ "$health_code" != "200" ]]; then
  die "API not reachable at $API_URL/health (got HTTP $health_code)"
fi

email="smoke-$(date +%s)-$$@example.com"
password="smoketest123"

echo "smoke-phase1: register $email"
register_json="$(curl -sf -X POST "$API_URL/auth/register" \
  -H 'Content-Type: application/json' \
  -d "{\"email\":\"$email\",\"password\":\"$password\"}")"

token="$(jq -r '.token' <<<"$register_json")"
[[ -n "$token" && "$token" != "null" ]] || die "register did not return token"

echo "smoke-phase1: create project"
project_json="$(curl -sf -X POST "$API_URL/projects" \
  -H "Authorization: Bearer $token" \
  -H 'Content-Type: application/json' \
  -d '{"title":"Smoke Test"}')"

project_id="$(jq -r '.id' <<<"$project_json")"
[[ -n "$project_id" && "$project_id" != "null" ]] || die "create project did not return id"

file_size="$(stat -c%s "$SAMPLE")"
filename="$(basename "$SAMPLE")"

echo "smoke-phase1: create upload session ($filename, $file_size bytes)"
upload_json="$(curl -sf -X POST "$API_URL/projects/$project_id/uploads" \
  -H "Authorization: Bearer $token" \
  -H 'Content-Type: application/json' \
  -d "{\"filename\":\"$filename\",\"contentType\":\"video/mp4\",\"totalSize\":$file_size,\"chunkSize\":$CHUNK_SIZE}")"

upload_id="$(jq -r '.uploadId' <<<"$upload_json")"
media_id="$(jq -r '.mediaId' <<<"$upload_json")"
server_chunk_size="$(jq -r '.chunkSize' <<<"$upload_json")"
[[ -n "$upload_id" && "$upload_id" != "null" ]] || die "create upload did not return uploadId"
[[ -n "$media_id" && "$media_id" != "null" ]] || die "create upload did not return mediaId"

num_chunks=$(( (file_size + server_chunk_size - 1) / server_chunk_size ))
echo "smoke-phase1: upload $num_chunks chunk(s)"

for ((index = 0; index < num_chunks; index++)); do
  start=$((index * server_chunk_size))
  remaining=$((file_size - start))
  if ((remaining > server_chunk_size)); then
    chunk_len=$server_chunk_size
  else
    chunk_len=$remaining
  fi

  tmp_chunk="$(mktemp)"
  dd if="$SAMPLE" of="$tmp_chunk" bs="$server_chunk_size" count=1 skip="$index" status=none 2>/dev/null

  chunk_code="$(curl -sf -o /dev/null -w '%{http_code}' -X PUT \
    "$API_URL/uploads/$upload_id/chunks/$index" \
    -H "Authorization: Bearer $token" \
    -H 'Content-Type: application/octet-stream' \
    -H "Content-Length: $chunk_len" \
    --data-binary "@$tmp_chunk")" || chunk_code="000"
  rm -f "$tmp_chunk"

  if [[ "$chunk_code" != "204" ]]; then
    die "chunk $index upload failed (HTTP $chunk_code)"
  fi
done

complete_code="$(curl -sf -o /dev/null -w '%{http_code}' -X POST \
  "$API_URL/uploads/$upload_id/complete" \
  -H "Authorization: Bearer $token")" || complete_code="000"
if [[ "$complete_code" != "204" ]]; then
  die "complete upload failed (HTTP $complete_code)"
fi

echo "smoke-phase1: poll media until ready (timeout ${POLL_TIMEOUT}s)"
deadline=$((SECONDS + POLL_TIMEOUT))
status=""

while ((SECONDS < deadline)); do
  media_json="$(curl -sf "$API_URL/projects/$project_id/media" \
    -H "Authorization: Bearer $token")"

  status="$(jq -r --arg mid "$media_id" '.[] | select(.id == $mid) | .status' <<<"$media_json")"
  duration="$(jq -r --arg mid "$media_id" '.[] | select(.id == $mid) | .durationSecs' <<<"$media_json")"

  echo "smoke-phase1: status=$status duration=$duration"
  if [[ "$status" == "ready" ]]; then
    echo "smoke-phase1: PASS (media $media_id ready, duration=${duration}s)"
    exit 0
  fi
  if [[ "$status" == "failed" ]]; then
    die "media processing failed"
  fi
  sleep "$POLL_INTERVAL"
done

die "timeout after ${POLL_TIMEOUT}s (last status: ${status:-unknown})"
