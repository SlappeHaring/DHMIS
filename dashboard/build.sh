#!/usr/bin/env sh
# Builds the dashboard: the web page first (it is baked into the program), then the program.
# Result: dashboard/bin/dhmis-dash  (one file; copy it anywhere). Needs Rust + Node.js; ./get.sh needs neither.
set -e
cd "$(dirname "$0")"
( cd web && npm install --no-audit --no-fund && npm run build )
cargo build --release
mkdir -p bin && cp target/release/dhmis-dash bin/dhmis-dash
echo
echo "Built: $(pwd)/bin/dhmis-dash"
echo "Run it from the DHMIS folder:  ./dashboard/bin/dhmis-dash"
