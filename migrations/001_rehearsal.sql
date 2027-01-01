-- Isolated staging schema. No runtime grants or usable credentials.
CREATE SCHEMA elembra_stage;
REVOKE ALL ON SCHEMA elembra_stage FROM PUBLIC;
SET LOCAL search_path = elembra_stage, pg_catalog;
CREATE TABLE tenants (
 id uuid PRIMARY KEY, name text NOT NULL, domain text, created_at timestamptz NOT NULL,
 updated_at timestamptz NOT NULL, recipient_visibility text
);
CREATE TABLE users (
 id uuid PRIMARY KEY, tenant_id uuid NOT NULL REFERENCES tenants, username text NOT NULL,
 email text NOT NULL, display_name text NOT NULL, storage_quota bigint NOT NULL,
 created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL, disabled_at timestamptz,
 is_admin boolean NOT NULL, UNIQUE(tenant_id,id)
);
CREATE TABLE user_groups (
 id uuid PRIMARY KEY, tenant_id uuid NOT NULL REFERENCES tenants, name text NOT NULL,
 description text, created_by uuid, created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL,
 archived_at timestamptz, UNIQUE(tenant_id,id),
 FOREIGN KEY(tenant_id,created_by) REFERENCES users(tenant_id,id)
);
CREATE TABLE group_members (
 id uuid PRIMARY KEY, tenant_id uuid NOT NULL, group_id uuid NOT NULL, user_id uuid NOT NULL,
 added_by uuid, added_at timestamptz NOT NULL, UNIQUE(group_id,user_id),
 FOREIGN KEY(tenant_id,group_id) REFERENCES user_groups(tenant_id,id),
 FOREIGN KEY(tenant_id,user_id) REFERENCES users(tenant_id,id),
 FOREIGN KEY(tenant_id,added_by) REFERENCES users(tenant_id,id)
);
CREATE TABLE folders (
 id uuid PRIMARY KEY, tenant_id uuid NOT NULL, name text NOT NULL, path text NOT NULL,
 owner_id uuid NOT NULL, parent_folder_id uuid, created_at timestamptz NOT NULL,
 updated_at timestamptz NOT NULL, starred_at timestamptz, deleted_at timestamptz,
 UNIQUE(tenant_id,id),
 FOREIGN KEY(tenant_id,owner_id) REFERENCES users(tenant_id,id),
 FOREIGN KEY(tenant_id,parent_folder_id) REFERENCES folders(tenant_id,id) DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX ON folders(parent_folder_id);
CREATE TABLE files (
 id uuid PRIMARY KEY, tenant_id uuid NOT NULL, name text NOT NULL, path text NOT NULL,
 owner_id uuid NOT NULL, parent_folder_id uuid, created_at timestamptz NOT NULL,
 modified_at timestamptz NOT NULL, starred_at timestamptz, deleted_at timestamptz,
 color text, mime_type text NOT NULL, current_version integer NOT NULL CHECK(current_version>0),
 content_hash text NOT NULL CHECK(content_hash ~ '^[0-9a-f]{64}$'),
 storage_key text NOT NULL CHECK(storage_key='blobs/'||content_hash),
 size bigint NOT NULL CHECK(size>=0), UNIQUE(tenant_id,id),
 FOREIGN KEY(tenant_id,owner_id) REFERENCES users(tenant_id,id),
 FOREIGN KEY(tenant_id,parent_folder_id) REFERENCES folders(tenant_id,id)
);
CREATE TABLE file_versions (
 id uuid PRIMARY KEY, tenant_id uuid NOT NULL, file_id uuid NOT NULL,
 version_number integer NOT NULL CHECK(version_number>0),
 content_hash text NOT NULL CHECK(content_hash ~ '^[0-9a-f]{64}$'),
 storage_key text NOT NULL CHECK(storage_key='blobs/'||content_hash),
 size bigint NOT NULL CHECK(size>=0), created_by uuid NOT NULL,
 created_at timestamptz NOT NULL, change_description text,
 UNIQUE(file_id,version_number),
 FOREIGN KEY(tenant_id,file_id) REFERENCES files(tenant_id,id),
 FOREIGN KEY(tenant_id,created_by) REFERENCES users(tenant_id,id)
);
-- Retain grant metadata as evidence only. No link tokens or password hashes.
CREATE TABLE shares (
 id uuid PRIMARY KEY, tenant_id uuid NOT NULL, file_id uuid, folder_id uuid,
 created_by uuid NOT NULL, recipient_user_id uuid, recipient_group_id uuid,
 permissions text NOT NULL CHECK(permissions IN ('View','Edit','Admin')),
 expires_at timestamptz, created_at timestamptz NOT NULL, revoked_at timestamptz,
 upload_only boolean NOT NULL, was_public boolean NOT NULL, was_protected boolean NOT NULL,
 CHECK(num_nonnulls(file_id,folder_id)=1),
 CHECK(num_nonnulls(recipient_user_id,recipient_group_id)+was_public::integer=1),
 CHECK(NOT upload_only OR folder_id IS NOT NULL),
 FOREIGN KEY(tenant_id,file_id) REFERENCES files(tenant_id,id),
 FOREIGN KEY(tenant_id,folder_id) REFERENCES folders(tenant_id,id),
 FOREIGN KEY(tenant_id,created_by) REFERENCES users(tenant_id,id),
 FOREIGN KEY(tenant_id,recipient_user_id) REFERENCES users(tenant_id,id),
 FOREIGN KEY(tenant_id,recipient_group_id) REFERENCES user_groups(tenant_id,id)
);
