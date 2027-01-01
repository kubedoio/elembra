CREATE TABLE elembra.items (
 tenant_id uuid NOT NULL, id uuid NOT NULL, owner_id uuid NOT NULL, parent uuid,
 name text NOT NULL CHECK (length(name) BETWEEN 1 AND 255 AND name NOT IN ('.','..')
    AND name !~ '[[:cntrl:]/]' AND position(chr(92) in name)=0),
 kind text NOT NULL CHECK (kind IN ('file','note','folder')),
 revision integer NOT NULL CHECK (revision>0), trashed boolean NOT NULL DEFAULT false,
 modified_at timestamptz NOT NULL DEFAULT now(),
 PRIMARY KEY(tenant_id,id), UNIQUE(tenant_id,owner_id,id),
 FOREIGN KEY(tenant_id,owner_id) REFERENCES elembra.accounts,
 FOREIGN KEY(tenant_id,owner_id,parent) REFERENCES elembra.items(tenant_id,owner_id,id)
);
CREATE UNIQUE INDEX live_names ON elembra.items(tenant_id,owner_id,parent,lower(name)) NULLS NOT DISTINCT WHERE NOT trashed;
CREATE TABLE elembra.versions (
 tenant_id uuid NOT NULL, item uuid NOT NULL, revision integer NOT NULL CHECK(revision>0),
 hash text NOT NULL CHECK(hash ~ '^[0-9a-f]{64}$'), size bigint NOT NULL CHECK(size>=0),
 body text, created_at timestamptz NOT NULL DEFAULT now(),
 PRIMARY KEY(tenant_id,item,revision), FOREIGN KEY(tenant_id,item) REFERENCES elembra.items
);
CREATE TABLE elembra.grants (
 tenant_id uuid NOT NULL, id uuid NOT NULL, item uuid NOT NULL, recipient uuid,
 digest bytea CHECK(octet_length(digest)=32), expires_at timestamptz NOT NULL,
 revoked boolean NOT NULL DEFAULT false,
 PRIMARY KEY(tenant_id,id), UNIQUE(tenant_id,digest),
 CHECK(num_nonnulls(recipient,digest)=1),
 FOREIGN KEY(tenant_id,item) REFERENCES elembra.items,
 FOREIGN KEY(tenant_id,recipient) REFERENCES elembra.accounts
);
CREATE INDEX grants_lookup ON elembra.grants(tenant_id,item,recipient) WHERE NOT revoked;
CREATE TABLE elembra.events (
 tenant_id uuid NOT NULL, actor uuid, item uuid NOT NULL, action text NOT NULL,
 occurred_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 FOREIGN KEY(tenant_id,actor) REFERENCES elembra.accounts,
 FOREIGN KEY(tenant_id,item) REFERENCES elembra.items
);
DO $$
DECLARE tbl text;
BEGIN
    FOREACH tbl IN ARRAY ARRAY['items','versions','grants','events'] LOOP
        EXECUTE format('ALTER TABLE elembra.%I ENABLE ROW LEVEL SECURITY',tbl);
        EXECUTE format('ALTER TABLE elembra.%I FORCE ROW LEVEL SECURITY',tbl);
        EXECUTE format($policy$CREATE POLICY tenant_scope ON elembra.%I
          USING (tenant_id = NULLIF(current_setting('elembra.tenant_id',true),'')::uuid)
          WITH CHECK (tenant_id = NULLIF(current_setting('elembra.tenant_id',true),'')::uuid)$policy$,tbl);
    END LOOP;
END $$;
