#!/usr/bin/env bash
# Сквозная проверка «Обмена результатами» против настоящего сервера общей базы (закрытый репозиторий
# abyss-helper-server; по умолчанию — рядом с этим репозиторием, иначе SERVER_DIR=…).
# Сервер запускается с временной базой и тестовым JWKS (тестовый RSA-ключ из его tests/fixtures), клиент —
# интеграционный тест src-tauri/tests/share_server.rs (вход по JWT, очередь, пересборка, группа, имя, удаление).
# STATS_MIN_PILOTS=1 — чтобы публичная статистика сервера была видна с одним тестовым аккаунтом.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
SERVER_DIR=${SERVER_DIR:-$(cd "$ROOT/.." && pwd)/abyss-helper-server}
PORT=${PORT:-8099}
JWKS_PORT=${JWKS_PORT:-8098}
DB=${DATABASE_PATH:-/tmp/share-e2e.db}
FIX="$SERVER_DIR/tests/fixtures"
[ -f "$FIX/test_rsa.pem" ] || { echo "нет $FIX/test_rsa.pem — укажите SERVER_DIR"; exit 2; }

rm -f "$DB" "$DB-wal" "$DB-shm"
tmp=$(mktemp -d)
cp "$FIX/jwks.json" "$tmp/jwks"
(cd "$SERVER_DIR" && cargo build -q)
python3 -m http.server "$JWKS_PORT" --bind 127.0.0.1 --directory "$tmp" >/dev/null 2>&1 &
JPID=$!
DATABASE_PATH="$DB" BIND="127.0.0.1:$PORT" EVE_JWKS_URL="http://127.0.0.1:$JWKS_PORT/jwks" ESI_AFFILIATION=false \
  TRUST_PROXY=false WEB_DIR="$tmp" STATS_MIN_PILOTS=1 RUST_LOG=warn "$SERVER_DIR/target/debug/abyss-server" serve &
SPID=$!
trap 'kill $SPID $JPID 2>/dev/null || true; rm -rf "$tmp"' EXIT
for _ in $(seq 1 50); do curl -fs "http://127.0.0.1:$PORT/healthz" >/dev/null && break; sleep 0.2; done
curl -fs "http://127.0.0.1:$PORT/healthz"; echo

sign() { python3 -I "$HERE/share_sign_jwt.py" "$FIX/test_rsa.pem" "$1" "$2"; }
export ABYSS_SHARE_E2E_URL="http://127.0.0.1:$PORT"
export ABYSS_SHARE_E2E_TOKEN=$(sign 95000001 "E2E Main")
export ABYSS_SHARE_E2E_TOKEN2=$(sign 95000002 "E2E Other")
export ABYSS_SHARE_E2E_TOKEN3=$(sign 95000001 "E2E Main")
export ABYSS_SHARE_E2E_BAD=$(python3 -I "$HERE/share_sign_jwt.py" "$FIX/other_rsa.pem" 95000003 "E2E Bad")
cd "$ROOT" && cargo test -p abyss-helper --test share_server -- --nocapture
