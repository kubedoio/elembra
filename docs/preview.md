# Local preview on a clean machine

This Compose profile binds the web port to loopback and uses PostgreSQL 16 plus a persistent local object directory. It assumes a trusted local machine, a private Compose network, an unused project name and fresh volumes. It has no upgrade path for old volumes. Keep it separate from RustShare and never mount a live data directory.

In Bash at the repository root with Docker Compose v2 and OpenSSL, generate secrets once. Preserve the file privately alongside encrypted backups. Losing the factor key prevents normal TOTP validation. Stop if a configuration already exists.

```bash
(umask 077; set -eC
  printf 'DB_PASSWORD=%s\nAPP_PASSWORD=%s\nFACTOR_KEY=%s\n' \
    "$(openssl rand -hex 32)" "$(openssl rand -hex 32)" "$(openssl rand -hex 32)" > .env
)
docker compose --profile operator build
docker compose up -d
read -rs -p 'Initial password (at least 15 characters) ' password
printf '%s\n' "$password" | docker compose run --rm -T operator provision "My team" manager
unset password
```

Record the returned workspace UUID. Open http://127.0.0.1:8080 and sign in with that UUID, manager and the password. Use Add member for a separate account. Stop with `docker compose stop`. Never remove volumes as part of an upgrade.

For operator-assisted TOTP enrollment run `docker compose run --rm -T operator enroll WORKSPACE_UUID LOGIN` privately. It replaces the existing factor immediately and revokes existing sessions. Import the URI into an authenticator and save the eight one-use recovery codes in a secure place. A recovery code replaces the second factor only. Password resets require the operator command below.

## Native setup

Build the web workspace with Node 24 using `npm ci --ignore-scripts` and `npm run build` inside apps/web. Run `cargo build --locked -p elembra-server` at the root. Apply migrations/runtime in order as database owner on a fresh PostgreSQL 16 database. Create a restricted login and apply deploy/runtime.sql with psql variable runtime set to its role name. Use the operator database URL for the provision and enroll commands only. Run the server with the restricted DATABASE_URL, ORIGIN, FACTOR_KEY and LOCAL_BLOBS pointing to a private existing directory. Serve only the built apps/web/build directory. Use distinct database and operating system credentials.

Without LOCAL_BLOBS the server selects S3 using AWS_BUCKET, AWS_REGION, AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY and optional HTTPS AWS_ENDPOINT. Require conditional puts. Do not mix stores. The local Compose example does not exercise S3.

OIDC is optional and requires an HTTPS origin, OIDC_ISSUER, OIDC_CLIENT_ID and OIDC_SECRET. Register /oidc/callback on that origin. The operator must explicitly map tenant, account, issuer and subject before login. No email linking or automatic provisioning is performed. Bind accounts without local TOTP only and require MFA at the provider. Local password login is disabled once mapped. Pending flows live in one server process for up to five minutes. This profile needs live provider qualification.

## Operational limits

The UI uses manual saves and optimistic revisions. Stale writes return 409. Notes are limited to 1 MiB and uploads to 16 MiB. The list is unpaginated. Search scans current names and Markdown text. Sharing is read-only for a named user, a group or a public link recipient, expires after seven days and can be revoked per document. Trash revokes all shares. Restoring does not reinstate them. Only empty folders can be trashed. File versions are retained indefinitely. Hold writes during backup and snapshot the entire PostgreSQL database, matching object tree and factor key together. Restore into an isolated system, reapply restricted grants, invalidate sessions and review links before any access.

## Sharing and account recovery

Managers can use Groups to add a user to a named group or remove a membership. The first addition creates the group. Group grants are read-only and use current membership at request time. Removing a member does not remove other independent grants. The service records membership changes. Use Revoke all shares to withdraw all grants for one item.

A public link can have a password of at least 15 characters. Share the password separately. Five failed attempts lock that link for 15 minutes. A valid password resets the failure counter. Passwords cannot be retrieved. Revoke and issue a new link if needed.

For verified local account recovery, a trusted operator can supply the replacement password over standard input to `docker compose run --rm -T operator reset-password WORKSPACE_UUID LOGIN`. This revokes sessions and resets the login failure counter. The second factor remains required. Disabled and OIDC accounts are excluded.

For an existing preview database, back up the database and objects first, then stop the app. Apply migrations matching the current schema version as the schema owner in an isolated clone. From schema 0003, run:

```sh
psql -1 -v ON_ERROR_STOP=1 -v runtime=elembra_app -f migrations/runtime/0004_sharing.sql -f migrations/runtime/0005_search.sql -f deploy/runtime.sql
```

From schema 0004, run:

```sh
psql -1 -v ON_ERROR_STOP=1 -v runtime=elembra_app -f migrations/runtime/0005_search.sql -f deploy/runtime.sql
```

Fresh Compose volumes apply all migrations during initialization. Rebuilding the application does not migrate an existing volume.
