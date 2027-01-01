# Elembra

A focused, self-hosted workspace for files and Markdown documents.

**Migration in progress.** This repository contains development code only.
There is no supported deployment or production upgrade yet. Keep RustShare
and its backups intact. Never submit production exports, secrets or private
security reports to this repository.

The first milestone is an independently tested domain library and an offline
migration rehearsal for the file and document store. See [the source project](https://github.com/kubedoio/rustshare)
for the existing application.

## Development

- [Local identity and tenant checks](docs/identity.md)
- [Scope](PRODUCT_SCOPE.md)
- [Extracted code and outstanding work](docs/provenance.md)
- [Offline data rehearsal](docs/rehearsal.md)

Use Rust 1.97.1 with rustfmt and Clippy, Node 24, Python 3.11+ and disposable PostgreSQL 16. The integration suite creates and drops uniquely named test databases on the cluster selected by TEST_DSN. The identity fixture also creates and drops a temporary restricted role. Use a disposable local cluster administrator with CREATEDB and CREATEROLE and environment-based libpq credentials. No snapshot or external storage is needed for tests.

```sh
python -m pip install -r tools/requirements.txt
./tools/check.sh
```
