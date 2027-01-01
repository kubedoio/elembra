#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
: "${TEST_DSN:?Set TEST_DSN to an isolated PostgreSQL test cluster}"
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked -p elembra-server
cargo test --locked --workspace
node --test apps/web/src/documents/*.test.mjs
python -m unittest discover -s tests -v
