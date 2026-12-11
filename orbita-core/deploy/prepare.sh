#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $EUID != 0 ]]
pkg-config --exists libcurl openssl
export CARGO_BUILD_JOBS=1
cargo check --locked
cargo test --locked
cargo clippy --locked
cargo build --release --locked
(cd web && pnpm install --frozen-lockfile && pnpm run build)
node --test tests/events.test.mjs
python3 -m unittest discover -s tests -v
node scripts/assets.mjs web/dist --compress > assets-0.8.json
cat deploy/assets-0.7.json assets-0.8.json
