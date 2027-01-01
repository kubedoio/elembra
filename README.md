# Elembra

A self-hosted workspace for files and Markdown notes. The Rust server serves a SvelteKit interface and stores versioned content under tenant-specific keys.

**Development preview only.** Keep RustShare and its backups intact. No production cutover or supported upgrade is available. Do not submit customer exports, secrets or confidential reports to this repository.

## Try it locally

[Local setup and limitations](docs/preview.md) covers an isolated Compose profile and a native installation. The UI supports folders, uploads, Markdown templates, revision history, search, read-only sharing, trash and restore.

## Engineering

- [Scope](PRODUCT_SCOPE.md)
- [Local identity](docs/identity.md)
- [Upstream extraction record](docs/provenance.md)
- [Offline data rehearsal](docs/rehearsal.md)
- [Release qualification](docs/qualification.md)

Use Rust 1.97.1 with rustfmt and Clippy, Node 24, Python 3.11+ and disposable PostgreSQL 16 with pg_dump and pg_restore on PATH. The test harness creates and drops uniquely named databases and roles. Set TEST_DSN to an isolated local cluster administrator with CREATEDB and CREATEROLE. Use standard libpq environment variables for authentication. No production credentials are needed.

```sh
python -m pip install -r tools/requirements.txt
(cd apps/web && npm ci --ignore-scripts && npm run build)
./tools/check.sh
python -m pip install playwright
CHROME_BIN="$(command -v google-chrome)" python tests/browser.py
```
