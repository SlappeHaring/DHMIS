#!/usr/bin/env sh
# Builds the dashboard: the web page first (it is baked into the program), then the program.
# Result: dashboard/bin/dhmis-dash  (one file; copy it anywhere). Needs Rust + Node.js; ./get.sh needs neither.
set -e
cd "$(dirname "$0")"
# The same locked build as CI (.github/workflows): exact versions from package-lock.json and Cargo.lock.
( cd web && npm ci --no-audit --no-fund && npm run build )
cargo build --release --locked
mkdir -p bin && cp target/release/dhmis-dash bin/dhmis-dash
echo
echo "Built: $(pwd)/bin/dhmis-dash"
echo "Run it from the DHMIS folder:  ./dashboard/bin/dhmis-dash"
