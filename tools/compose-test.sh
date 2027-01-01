#!/usr/bin/env bash
# Disposable GitHub-hosted CI project only.
set -euo pipefail
test "${GITHUB_ACTIONS:-}" = true
export DB_PASSWORD="$(openssl rand -hex 32)"
export APP_PASSWORD="$(openssl rand -hex 32)"
export FACTOR_KEY="$(openssl rand -hex 32)"
export COMPOSE_PROJECT_NAME="test-$(openssl rand -hex 12)"
export COMPOSE_PROFILES=operator
cleanup() {
  docker compose down --volumes
}
trap cleanup EXIT
docker compose config --quiet
docker compose build app
docker compose up -d app
password="$(openssl rand -hex 24)"
tenant="$(printf '%s\n' "$password" | docker compose run --rm --no-deps -T operator provision Smoke owner)"
export tenant password
python tools/compose_http.py create
docker compose up -d --force-recreate --no-deps app
python tools/compose_http.py verify
