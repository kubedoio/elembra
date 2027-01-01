# Preview qualification

Release decision is **NOT READY**. This branch is a development preview. It neither migrates a live installation nor publishes a release.

| Area | Automated coverage | Still required |
|---|---|---|
| Identity | Local enrollment, role restrictions, lockout, session expiry and invalidation, TOTP and recovery replay | Live OIDC, operator recovery procedures, concurrent load, operator security review |
| Content | Loopback HTTP checks with multiple users and tenants, binary round trip, integrity failure, version conflict and restore | Real S3 and large datasets, orphan handling, quotas, attachment editing and full group policy |
| Sharing | Named, group and password-protected public reads, revoked access, search and history restrictions | Grant lifecycle and audit review |
| Web | Static production build, Chromium login, edit, reload, trash and restore, narrow layout | Full accessibility, cross-browser and deployment validation |
| Recovery | Synthetic staged import, disabled runtime conversion, pg_dump and pg_restore with copied local versions | Review actual customer snapshots in private, reconcile excluded data, permissions, rollback and recovery time |
| Delivery | Locked build and Compose container recreation test | Deployment acceptance, external security review, private remediation reconciliation, SBOM, signed artifacts, operator approval |

The service uses a single process, a bounded upload size, direct PostgreSQL reads and content-addressed object writes. Failed database transactions can leave unreferenced blobs. Do not delete them without a complete inventory. Do not advertise production suitability or close upstream remediation issues on the basis of these tests.
