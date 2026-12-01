#!/usr/bin/env bash
# Started by Claude Code (.mcp.json) as the "hexstrike" MCP server.
# 1. finds HexStrike, 2. starts its server on 127.0.0.1 if it isn't running yet, 3. runs its MCP client.
# Nothing may be printed to stdout here: stdout is the MCP channel. Messages go to stderr.
set -u
PORT="${HEXSTRIKE_PORT:-8888}"
URL="http://127.0.0.1:$PORT"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
LOG="$ROOT/.worker/hexstrike-server.log"

# Where is HexStrike? $HEXSTRIKE_DIR first, then the usual places (Kali package, git clones).
DIR=""
for d in "${HEXSTRIKE_DIR:-}" /usr/share/hexstrike-ai /opt/hexstrike-ai "$HOME/hexstrike-ai" "$ROOT/../hexstrike-ai"; do
  if [ -n "$d" ] && [ -f "$d/hexstrike_mcp.py" ]; then DIR="$d"; break; fi
done
if [ -z "$DIR" ]; then
  echo "hexstrike: not found. Install it (agent/setup/hexstrike.md) or set HEXSTRIKE_DIR to its folder." >&2
  exit 1
fi

# Use HexStrike's own venv when it has one.
PY=python3
for v in "$DIR/hexstrike-env/bin/python" "$DIR/venv/bin/python" "$DIR/.venv/bin/python"; do
  if [ -x "$v" ]; then PY="$v"; break; fi
done

up() { curl -fsS -m 2 "$URL/health" >/dev/null 2>&1; }

if ! up; then
  mkdir -p "$ROOT/.worker"
  echo "hexstrike: starting the server on 127.0.0.1:$PORT (log: $LOG)" >&2
  # Localhost only, never 0.0.0.0. Detached so it keeps running for the next Claude session.
  ( cd "$DIR" && HEXSTRIKE_HOST=127.0.0.1 HEXSTRIKE_PORT="$PORT" \
      setsid "$PY" hexstrike_server.py --port "$PORT" </dev/null >>"$LOG" 2>&1 & )
  for _ in $(seq 1 30); do up && break; sleep 1; done
  up || echo "hexstrike: the server did not answer on $URL within 30 s; see $LOG" >&2
fi

cd "$DIR" && exec "$PY" hexstrike_mcp.py --server "$URL"
