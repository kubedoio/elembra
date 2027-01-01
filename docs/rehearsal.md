# Offline rehearsal

Use an isolated restored snapshot of the pinned schema, a trusted, immutable local mirror of its blobs directory and a fresh PostgreSQL 16 target. No S3 credentials are needed. Never run against production. The source role needs full read access to the eight tables. The target owner must be able to create a schema. Use different database names and credentials. The target name must start with elembra_rehearsal_ and the database must be empty.

Use Python 3.11+ in a virtual environment. Set SOURCE_DSN and TARGET_DSN through a private environment or libpq service references. Use a private workspace outside any Git checkout for data.

```sh
python -m pip install -r tools/requirements.txt
python tools/rehearse.py /private/snapshot/blobs /private/new-run
```

The first argument directly contains the objects named by lowercase SHA-256. The output path must be new with a trusted, existing parent outside the source. Budget space per tenant, including historical versions. The program opens a read-only repeatable-read source snapshot, streams explicit columns into a new elembra_stage schema, checks row counts, hierarchy, references and current versions, and reads back each copied object to check size and SHA-256. It rejects unsupported object keys.

Inspect COMPLETE.json and compare the reported counts with the snapshot. Treat both the target and filesystem as sensitive. The database and filesystem cannot commit atomically. Failed runs can leave a private partial directory or a committed staging schema without a marker. Quarantine incomplete results and retry with fresh targets. The source remains the rollback path.

This rehearsal stages tenants, selected user fields, groups, memberships, folders, files, versions and inactive share evidence. It copies Markdown and attachments represented as ordinary files without interpreting their contents. It does not activate accounts, grants or links. No passwords, sessions, tokens, audit streams, organization administrator assignments, application-specific tables or provider settings are migrated. Preserve the complete original system. A completion marker certifies only this subset.

## Rehearse the runtime import

After completing the first step, keep TARGET_DSN pointed to the rehearsal database and define QUARANTINE_DSN for a separate new database named elembra_quarantine_ followed by a unique suffix. From the repository root run `python -m tools.quarantine /private/new-run`. The loader checks the completion record, counts, object hashes, lengths, ancestry and current revisions. It builds the runtime schema inside a single transaction. The tenant-scoped mirror remains the object tree. Preserve it together with the database.

All imported tenants and accounts are disabled. Logins are synthetic. Old grants are not activated and manager rights are not copied. The stage and original remain essential evidence for user mapping, historical attribution, original paths, group grants and policy review. No activation script is supplied. Unsupported sizes, conflicting paths and invalid Markdown fail the transaction. This conversion covers ordinary files and folders only. Never treat it as a complete substitute for the original installation.
