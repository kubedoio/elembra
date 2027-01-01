CREATE TABLE elembra.groups (
    tenant_id uuid NOT NULL REFERENCES elembra.tenants,
    id uuid NOT NULL,
    name text COLLATE "C" NOT NULL CHECK (name ~ '^[a-z0-9][a-z0-9._-]{0,62}$'),
    PRIMARY KEY (tenant_id,id), UNIQUE(tenant_id,name)
);
CREATE TABLE elembra.memberships (
    tenant_id uuid NOT NULL,
    group_id uuid NOT NULL,
    account_id uuid NOT NULL,
    PRIMARY KEY (tenant_id,group_id,account_id),
    FOREIGN KEY (tenant_id,group_id) REFERENCES elembra.groups,
    FOREIGN KEY (tenant_id,account_id) REFERENCES elembra.accounts
);
ALTER TABLE elembra.groups ENABLE ROW LEVEL SECURITY;
ALTER TABLE elembra.groups FORCE ROW LEVEL SECURITY;
ALTER TABLE elembra.memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE elembra.memberships FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_scope ON elembra.groups
 USING (tenant_id=NULLIF(current_setting('elembra.tenant_id',true),'')::uuid);
CREATE POLICY tenant_scope ON elembra.memberships
 USING (tenant_id=NULLIF(current_setting('elembra.tenant_id',true),'')::uuid);

ALTER TABLE elembra.grants
    DROP CONSTRAINT grants_check,
    ADD COLUMN group_id uuid,
    ADD COLUMN password_hash text,
    ADD COLUMN attempts integer NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 4),
    ADD COLUMN locked_until timestamptz,
    ADD CONSTRAINT exactly_one_target CHECK(num_nonnulls(group_id,recipient,digest)=1),
    ADD CONSTRAINT protected_link CHECK(password_hash IS NULL OR (digest IS NOT NULL AND password_hash LIKE '$argon2id$%')),
    ADD FOREIGN KEY (tenant_id,group_id) REFERENCES elembra.groups;

CREATE FUNCTION elembra.in_group(t uuid,g uuid,u uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY INVOKER SET search_path=pg_catalog AS $$
 SELECT EXISTS(SELECT 1 FROM elembra.memberships WHERE tenant_id=t AND group_id=g AND account_id=u)
$$;

CREATE TABLE elembra.membership_events (
    tenant_id uuid NOT NULL,
    actor uuid NOT NULL,
    group_id uuid NOT NULL,
    account_id uuid NOT NULL,
    removed boolean NOT NULL,
    occurred_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY(tenant_id,actor) REFERENCES elembra.accounts,
    FOREIGN KEY(tenant_id,group_id) REFERENCES elembra.groups,
    FOREIGN KEY(tenant_id,account_id) REFERENCES elembra.accounts
);
ALTER TABLE elembra.membership_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE elembra.membership_events FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_scope ON elembra.membership_events
 USING (tenant_id=NULLIF(current_setting('elembra.tenant_id',true),'')::uuid);
