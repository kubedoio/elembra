# Local identity boundary

This milestone adds an async Rust library and PostgreSQL runtime schema. It does not start a server. No staged records become authorized users. Apply migrations/runtime/0001_identity.sql once in a transaction on a fresh runtime database. Never apply the offline rehearsal schema to that database.

## Trust model

- A trusted operator provisions a new tenant and first manager atomically. Keep this database connection away from request handling. There is no public signup or default account.
- The application uses a non-owner role with no superuser or BYPASSRLS rights. The restricted grants exercised in tests/test_identity.py include UPDATE on tenant name to allow row locks. They exclude tenant creation, role assignment and password changes. A new account defaults to member.
- Tenant context is transaction-local. Both queries and forced PostgreSQL row policies restrict tenant rows. The trusted database client can set the context, so this protects against missing query predicates, not arbitrary SQL execution. Do not expose a SQL interface to users.
- Every authenticated operation checks the token against the requested tenant and current account status. Manager mutations lock and recheck the session and role inside the write transaction. Treat an authenticated Principal as a snapshot. A manager can enroll and disable members in that tenant only. This confers no file access or global administration rights.
- The schema never reads elembra_stage. Legacy manager flags, credentials, public links and sessions do not bootstrap permissions.

## Initial policy choices

Logins use lowercase ASCII within a tenant. New passwords require at least 15 characters and at most 1024 bytes. Argon2 work runs on blocking threads with four concurrent slots per process. Five consecutive failures lock that account for 15 minutes. Unknown, locked and disabled accounts use discarded password verification. Service capacity errors are distinct from invalid credentials.

Opaque sessions expire after eight hours. Only the SHA-256 digest of a random 32-byte token is persisted. Never log the exposed token. Logout revokes that session. Changes to account status, password hash, role or tenant status revoke affected sessions in the same transaction. Re-enabling an account cannot reactivate old credentials.

## Additional safeguards

The second migration introduces encrypted TOTP seeds, replay checks, single-use recovery codes and explicit OIDC subject mapping. The server requires a restricted database login. Membership administration conveys no access to another account’s files. See [the preview guide](preview.md) for limits. The local test harness explicitly runs the Rust database scenario skipped in standalone cargo test.
