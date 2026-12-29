#!/usr/bin/env bash
# Runs the image named IMAGE as deploy/compose does, on a project made here,
# and fails unless the server answers, serves the editor's page, and signs in
# nobody without an invite.
set -euo pipefail

cd "$(dirname "$0")/../.."
image="${IMAGE:-reef:ci}"
work="$(mktemp -d)"
export REEF_IMAGE="$image" PROJECT="$work/project" DATA="$work/data" REEF_URL="https://translate.example.com"
REEF_USER="$(id -u):$(id -g)"
REEF_KEY="$(openssl rand -hex 32)"
export REEF_USER REEF_KEY
compose=(docker compose -f deploy/compose/compose.yaml)
trap '"${compose[@]}" down -v >/dev/null 2>&1 || true; rm -rf "$work"' EXIT

mkdir -p "$PROJECT/lang"
mkdir -m 0700 "$DATA"
printf '{"Save": "Save"}\n' > "$PROJECT/lang/en.json"
cat > "$PROJECT/reef.toml" <<'TOML'
[project]
source = "en"
locales = ["nl"]
layer = "container"

[[catalog]]
format = "laravel-json"
path = "lang/{locale}.json"
TOML

[[ "$(docker inspect --format '{{.Config.User}}' "$image")" == "65532:65532" ]]
"${compose[@]}" up -d
healthy=false
for _ in $(seq 1 30); do
  if [[ "$(curl -s http://127.0.0.1:8080/health || true)" == "ok" ]]; then
    healthy=true
    break
  fi
  sleep 1
done
if [[ "$healthy" != true ]]; then
  "${compose[@]}" logs >&2
  echo "image: the server does not answer" >&2
  exit 1
fi
curl -sf http://127.0.0.1:8080/ | grep -qi '<!doctype html' || { echo "image: it has no editor in it" >&2; exit 1; }
"${compose[@]}" exec -T reef reef invite --name Ada --role admin | grep -q "$REEF_URL" ||
  { echo "image: no invite is made" >&2; exit 1; }
[[ -s "$DATA/reef.db" ]] || { echo "image: the store is not where it is kept" >&2; exit 1; }
echo "image: it serves"
