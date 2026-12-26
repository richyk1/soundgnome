#!/usr/bin/env bash
# Build this checkout and put it live on this machine.
#
# Builds outside the live files, backs up, swaps, checks, and puts the previous
# version back (database included) if a check fails. The server only restarts
# when its binary changed.
#
# Usage:
#   pnpm ship
#   SOUNDOME_SERVICE=name SOUNDOME_URL=http://localhost:8777 pnpm ship
set -euo pipefail
umask 022

SERVICE="${SOUNDOME_SERVICE:-soundgnome-server}"
URL="${SOUNDOME_URL:-http://localhost:8100}"
BACKUPS="${SOUNDOME_BACKUPS:-$HOME/backups}"
KEEP=5

cd "$(dirname "${BASH_SOURCE[0]}")/.."
ROOT="$PWD"
BUILD="$ROOT/target/deploy"
LIVE_BIN="$ROOT/target/release/soundome-server"
LIVE_WEB="$ROOT/data/web"
DB="$ROOT/data/soundome.db"
NEW_BIN="$BUILD/release/soundome-server"
NEW_WEB="$BUILD/web"

exec 9>"$ROOT/data/.deploy.lock"
flock -n 9 || { echo "Another deploy is running."; exit 1; }

echo "Building web app"
pnpm --silent --filter @soundome/web build --outDir "$NEW_WEB" --emptyOutDir --logLevel error

echo "Building server"
# Published builds keep full LTO from Cargo.toml. It costs minutes per build, so
# local deploys turn it off and compile incrementally.
# The fastest linker installed wins. GCC has no -fuse-ld=wild, so wild is found as
# `ld` in its own folder.
if [ -x "$HOME/.local/lib/wild/ld" ]; then
  export RUSTFLAGS="${RUSTFLAGS:-} -C linker-features=-lld -C link-arg=-B$HOME/.local/lib/wild"
elif command -v mold >/dev/null; then
  export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-fuse-ld=mold"
fi
CARGO_TARGET_DIR="$BUILD" \
CARGO_PROFILE_RELEASE_LTO=off \
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=256 \
CARGO_PROFILE_RELEASE_INCREMENTAL=true \
  cargo build --quiet --release -p soundome-server

counts() { curl -sf -m 20 "$URL/api/library/counts"; }

wait_healthy() {
  for _ in $(seq 30); do
    curl -sf -m 5 -o /dev/null "$URL/health" && return 0
    sleep 1
  done
  return 1
}

restart=true
cmp -s "$NEW_BIN" "$LIVE_BIN" && restart=false

if $restart; then
  # Tasks from before the last server start can stay "Running" forever; only
  # tasks created since then are real work that a restart would interrupt.
  started=$(date -d "$(systemctl --user show "$SERVICE" -p ActiveEnterTimestamp --value)" +%s)
  active=$(curl -sf -m 20 "$URL/api/tasks" | STARTED="$started" python3 -c '
import datetime, json, os, sys
def ts(s):
    d = datetime.datetime.fromisoformat(s.replace("Z", "+00:00"))
    return (d if d.tzinfo else d.replace(tzinfo=datetime.timezone.utc)).timestamp()
for t in json.load(sys.stdin):
    if t["status"] in ("Pending", "Running") and ts(t["created_at"]) >= float(os.environ["STARTED"]):
        print(t["label"])')
  if [[ -n "$active" ]]; then
    printf 'Not deploying, these tasks are still running:\n%s\n' "$active"
    exit 1
  fi
fi

before=$(counts)
backup="$BACKUPS/soundgnome-deploy-$(date +%Y%m%d-%H%M%S)"
(umask 077; mkdir -p "$backup")
cp -a "$LIVE_WEB" "$backup/web"

swap_web() {
  rm -rf "$LIVE_WEB.new"
  cp -r "$1" "$LIVE_WEB.new"
  rm -rf "$LIVE_WEB"
  mv "$LIVE_WEB.new" "$LIVE_WEB"
}

db_saved=false
rollback() {
  trap - ERR INT TERM
  set +e
  echo "Deploy failed, restoring the previous version"
  if $restart; then
    systemctl --user stop "$SERVICE"
    journalctl --user -u "$SERVICE" -n 50 --no-pager -o cat >"$backup/failed.log"
    [[ -f "$backup/soundome-server" ]] && install -m 755 "$backup/soundome-server" "$LIVE_BIN"
    if $db_saved; then
      rm -f "$DB-wal" "$DB-shm"
      install -m 644 "$backup/soundome.db" "$DB"
    fi
  fi
  swap_web "$backup/web"
  $restart && systemctl --user start "$SERVICE"
  if wait_healthy; then
    echo "Previous version is back. Details: $backup"
  else
    echo "Previous version did NOT come back. Backup: $backup"
  fi
  exit 1
}
trap rollback ERR INT TERM

if $restart; then
  echo "Restarting server"
  cp -p "$LIVE_BIN" "$backup/soundome-server"
  systemctl --user stop "$SERVICE"
  python3 - "$DB" "$backup/soundome.db" <<'PY'
import os, sqlite3, sys
os.umask(0o077)
src, dst = (sqlite3.connect(p) for p in sys.argv[1:])
src.backup(dst)
dst.execute("pragma journal_mode=delete")
assert dst.execute("pragma integrity_check").fetchone()[0] == "ok"
PY
  db_saved=true
  install -m 755 "$NEW_BIN" "$LIVE_BIN"
fi

swap_web "$NEW_WEB"
if $restart; then systemctl --user start "$SERVICE"; fi

wait_healthy
curl -sf -m 10 "$URL/" | cmp -s - "$NEW_WEB/index.html"
after=$(counts)
[[ "$before" == "$after" ]]
trap - ERR INT TERM

find "$BACKUPS" -maxdepth 1 -type d -name 'soundgnome-deploy-*' | sort -r | tail -n +$((KEEP + 1)) | xargs -r -d '\n' rm -rf --

if $restart; then echo "Live. Server restarted."; else echo "Live. Web app only, no restart."; fi
echo "Library: $after"
echo "Backup:  $backup"
