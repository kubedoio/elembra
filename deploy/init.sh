#!/bin/sh
set -eu
psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" <<'SQL'
BEGIN;
\getenv app_password APP_PASSWORD
CREATE ROLE elembra_app LOGIN PASSWORD :'app_password';
\i /schema/0001_identity.sql
\i /schema/0002_credentials.sql
\i /schema/0003_documents.sql
\i /schema/0004_sharing.sql
\i /schema/0005_search.sql
\set runtime elembra_app
\i /runtime.sql
COMMIT;
SQL
