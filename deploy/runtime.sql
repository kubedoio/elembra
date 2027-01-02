-- Substitute the restricted role identifier using psql -v runtime=...
GRANT USAGE ON SCHEMA elembra TO :"runtime";
GRANT SELECT ON elembra.tenants,elembra.accounts,elembra.sessions TO :"runtime";
GRANT UPDATE(name) ON elembra.tenants TO :"runtime";
GRANT INSERT(tenant_id,account_id,login,password_hash),UPDATE(active,failures,locked_until,last_step,recovery)
 ON elembra.accounts TO :"runtime";
GRANT INSERT(tenant_id,account_id,digest),UPDATE(revoked_at) ON elembra.sessions TO :"runtime";
GRANT SELECT,INSERT ON elembra.items,elembra.versions,elembra.grants TO :"runtime";
GRANT UPDATE(revision,modified_at,name,parent,trashed,search_vector) ON elembra.items TO :"runtime";
GRANT UPDATE(revoked) ON elembra.grants TO :"runtime";
GRANT INSERT ON elembra.events TO :"runtime";
GRANT SELECT, INSERT ON elembra.groups, elembra.memberships TO :"runtime";
GRANT DELETE ON elembra.memberships TO :"runtime";
GRANT UPDATE(attempts,locked_until) ON elembra.grants TO :"runtime";
GRANT INSERT ON elembra.membership_events TO :"runtime";
