-- Apply as the schema owner in a fresh runtime database.
CREATE SCHEMA elembra;
REVOKE ALL ON SCHEMA elembra FROM PUBLIC;

CREATE TABLE elembra.tenants (
    tenant_id uuid PRIMARY KEY,
    name text NOT NULL CHECK (length(btrim(name)) BETWEEN 1 AND 200),
    active boolean NOT NULL DEFAULT true
);

CREATE TABLE elembra.accounts (
    tenant_id uuid NOT NULL REFERENCES elembra.tenants,
    account_id uuid NOT NULL,
    login text COLLATE "C" NOT NULL CHECK (login ~ '^[a-z0-9][a-z0-9._@+-]{0,127}$'),
    password_hash text NOT NULL CHECK (password_hash LIKE '$argon2id$%'),
    role text NOT NULL DEFAULT 'member' CHECK (role IN ('member','manager')),
    active boolean NOT NULL DEFAULT true,
    failures integer NOT NULL DEFAULT 0 CHECK (failures BETWEEN 0 AND 4),
    locked_until timestamptz,
    PRIMARY KEY (tenant_id, account_id),
    UNIQUE (tenant_id, login)
);

CREATE TABLE elembra.sessions (
    tenant_id uuid NOT NULL,
    account_id uuid NOT NULL,
    digest bytea NOT NULL CHECK (octet_length(digest)=32),
    issued_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL DEFAULT now()+interval '8 hours',
    revoked_at timestamptz,
    PRIMARY KEY (tenant_id,digest),
    FOREIGN KEY (tenant_id,account_id) REFERENCES elembra.accounts,
    CHECK (expires_at > issued_at AND expires_at <= issued_at+interval '8 hours')
);
CREATE INDEX sessions_by_account ON elembra.sessions(tenant_id,account_id) WHERE revoked_at IS NULL;

-- Account changes permanently invalidate old credentials, even after re-enabling.
CREATE FUNCTION elembra.invalidate_sessions() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog AS $$
BEGIN
    UPDATE elembra.sessions SET revoked_at=clock_timestamp()
    WHERE tenant_id=NEW.tenant_id AND account_id=NEW.account_id AND revoked_at IS NULL;
    RETURN NEW;
END $$;
CREATE TRIGGER invalidate_account_sessions AFTER UPDATE OF active,role,password_hash
ON elembra.accounts FOR EACH ROW EXECUTE FUNCTION elembra.invalidate_sessions();

DO $$
DECLARE tbl text;
BEGIN
    FOREACH tbl IN ARRAY ARRAY['tenants','accounts','sessions'] LOOP
        EXECUTE format('ALTER TABLE elembra.%I ENABLE ROW LEVEL SECURITY',tbl);
        EXECUTE format('ALTER TABLE elembra.%I FORCE ROW LEVEL SECURITY',tbl);
        EXECUTE format($policy$CREATE POLICY tenant_scope ON elembra.%I
          USING (tenant_id = NULLIF(current_setting('elembra.tenant_id',true),'')::uuid)
          WITH CHECK (tenant_id = NULLIF(current_setting('elembra.tenant_id',true),'')::uuid)$policy$,tbl);
    END LOOP;
END $$;

CREATE FUNCTION elembra.invalidate_tenant_sessions() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog AS $$
BEGIN
    UPDATE elembra.sessions SET revoked_at=clock_timestamp()
    WHERE tenant_id=NEW.tenant_id AND revoked_at IS NULL;
    RETURN NEW;
END $$;
CREATE TRIGGER invalidate_tenant_sessions AFTER UPDATE OF active
ON elembra.tenants FOR EACH ROW EXECUTE FUNCTION elembra.invalidate_tenant_sessions();
