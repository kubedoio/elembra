# Extraction ledger

[Upstream snapshot](https://github.com/kubedoio/rustshare/tree/fd9dfc908be8742087b6c5bed079a40e80f089b5) by RustShare Contributors, Apache-2.0. Original history and contributor records remain upstream. The Git tree was 4985bd193b025ccf39b87b41a594b2222ff80a64. This is a selective extraction from 2,051 tracked paths. The old repository remains authoritative.

| Upstream | Elembra | Changes |
|---|---|---|
| backend/crates/core/src/domain/{file,folder,file_version}.rs | crates/core/src | Retained models and tests. Removed replication status. File and version keys include tenant and validate the digest. |
| backend/crates/crypto/src/password.rs | crates/core/src/password.rs | Unmodified Argon2 primitive and tests. No authentication endpoint. |
| frontend/src/lib/editor/{paths,validation,types}.ts and corresponding path and validation tests | apps/web/src/documents | Preserved both layouts and sidecars. Reduced type surface, removed link builders, adapted tests to Node. |
| backend/migrations/20261107150000_elembra_schema.sql and 20261120100000_archive_user_groups.sql | tests/source.sql | Eight table definitions and archived group column only. No production data. |
| LICENSE, rust-toolchain.toml, Cargo.lock | Root | Retained license and compiler. Cargo pruned the lock to the selected dependencies. |

## Dependency decisions

The storage crate imports memory, integration events and resource authorization. Resource authorization includes messaging types. The server initializes application routes together. Copying these crates wholesale would defeat the scope reduction. Implement focused PostgreSQL and S3 adapters against the extracted contracts. Keep source storage keys only in the staging ledger. The new physical object path is tenant UUID followed by the old key.

The 357 SQLx metadata files, old server, existing deployment manifests and mixed application UI remain upstream. Regenerate metadata for reviewed queries. The path helpers resolve legacy layouts for compatibility only. They are never authority to access a file.

## Initial extraction backlog (see qualification.md for current status)

- Reconcile inherited requirements with RustShare #742 and the confidential process in #807 through the authorized owners. No clearance is implied by this extraction.
- Implement account enrollment, OIDC, MFA and session revocation (#792), tenant-scoped repositories and authorization (#793, #804–806). Review inherited privileges before activation.
- Implement actual file operations, search, sharing and revocation, audit (#772), content isolation (#744), storage protection (#745), deployment configuration (#757) and the web interface.
- Test full source restores, audit retention, administrative assignments, unsupported records, disabled accounts, public link reissue, rollback and identity recovery. Verify all object versions against a consistent snapshot.
- Qualify upgrades and signed artifacts (#611, #644) and independent review (#791). Keep external integrations excluded. No RustShare issue is closed by this import.

The preview also carries forward docs/assets/branding/elembra-mark.svg from the pinned source as apps/web/static/mark.svg.
