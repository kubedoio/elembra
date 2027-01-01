-- RustShare fixture subset. See docs/provenance.md.
CREATE TABLE public.file_versions (
    id uuid NOT NULL,
    file_id uuid NOT NULL,
    version_number integer NOT NULL,
    content_hash character varying(64) NOT NULL,
    storage_key character varying(255) NOT NULL,
    size bigint NOT NULL,
    created_by uuid NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    change_description text,
    replication_state character varying(32) DEFAULT 'primary_written'::character varying NOT NULL,
    tenant_id uuid DEFAULT '00000000-0000-0000-0000-000000000000'::uuid NOT NULL
);
CREATE TABLE public.files (
    id uuid NOT NULL,
    name character varying(255) NOT NULL,
    path text NOT NULL,
    size bigint NOT NULL,
    mime_type character varying(255) NOT NULL,
    content_hash character varying(64) NOT NULL,
    storage_key character varying(255) NOT NULL,
    owner_id uuid NOT NULL,
    parent_folder_id uuid,
    current_version integer DEFAULT 1 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    modified_at timestamp with time zone DEFAULT now() NOT NULL,
    tenant_id uuid DEFAULT '00000000-0000-0000-0000-000000000000'::uuid NOT NULL,
    starred_at timestamp with time zone,
    deleted_at timestamp with time zone,
    color text
);
CREATE TABLE public.folders (
    id uuid NOT NULL,
    name character varying(255) NOT NULL,
    path text NOT NULL,
    owner_id uuid NOT NULL,
    parent_folder_id uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    tenant_id uuid DEFAULT '00000000-0000-0000-0000-000000000000'::uuid NOT NULL,
    starred_at timestamp with time zone,
    deleted_at timestamp with time zone
);
CREATE TABLE public.group_members (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    group_id uuid NOT NULL,
    user_id uuid NOT NULL,
    added_by uuid,
    added_at timestamp with time zone DEFAULT now() NOT NULL
);
CREATE TABLE public.shares (
    id uuid NOT NULL,
    file_id uuid,
    share_token character varying(255),
    created_by uuid NOT NULL,
    permissions character varying(20) NOT NULL,
    password_hash character varying(255),
    expires_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    access_count integer DEFAULT 0 NOT NULL,
    revoked_at timestamp with time zone,
    last_accessed_at timestamp with time zone,
    recipient_user_id uuid,
    folder_id uuid,
    upload_only boolean DEFAULT false NOT NULL,
    tenant_id uuid DEFAULT '00000000-0000-0000-0000-000000000000'::uuid NOT NULL,
    recipient_group_id uuid,
    CONSTRAINT check_permissions CHECK (((permissions)::text = ANY ((ARRAY['View'::character varying, 'Edit'::character varying, 'Admin'::character varying])::text[]))),
    CONSTRAINT check_share_recipient CHECK ((((share_token IS NOT NULL) AND (recipient_user_id IS NULL) AND (recipient_group_id IS NULL)) OR ((share_token IS NULL) AND (recipient_user_id IS NOT NULL) AND (recipient_group_id IS NULL)) OR ((share_token IS NULL) AND (recipient_user_id IS NULL) AND (recipient_group_id IS NOT NULL)))),
    CONSTRAINT check_share_target CHECK ((((file_id IS NOT NULL) AND (folder_id IS NULL)) OR ((file_id IS NULL) AND (folder_id IS NOT NULL)))),
    CONSTRAINT check_upload_only_folder_only CHECK (((upload_only = false) OR (folder_id IS NOT NULL)))
);
CREATE TABLE public.tenants (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name text NOT NULL,
    domain text,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    recipient_visibility text DEFAULT 'AdminOnly'::text,
    CONSTRAINT chk_recipient_visibility CHECK ((recipient_visibility = ANY (ARRAY['AdminOnly'::text, 'AllRecipients'::text, 'SameGroupOnly'::text])))
);
CREATE TABLE public.user_groups (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name text NOT NULL,
    description text,
    created_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    external_id text,
    tenant_id uuid DEFAULT '00000000-0000-0000-0000-000000000000'::uuid NOT NULL
);
CREATE TABLE public.users (
    id uuid NOT NULL,
    username character varying(255) NOT NULL,
    email character varying(255) NOT NULL,
    password_hash character varying(255) NOT NULL,
    display_name character varying(255) NOT NULL,
    is_admin boolean DEFAULT false NOT NULL,
    storage_quota bigint NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    theme text DEFAULT 'system'::text NOT NULL,
    disabled_at timestamp with time zone,
    name character varying(255),
    surname character varying(255),
    avatar_path character varying(500),
    email_sharing_enabled boolean DEFAULT true NOT NULL,
    external_id text,
    tenant_id uuid DEFAULT '00000000-0000-0000-0000-000000000000'::uuid NOT NULL,
    trash_retention_days integer DEFAULT 30,
    dashboard_config jsonb DEFAULT '{"sections": [], "application_order": [], "enabled_applications": []}'::jsonb NOT NULL,
    credentials_revoked_at timestamp with time zone,
    credential_version bigint DEFAULT 0 NOT NULL,
    CONSTRAINT check_theme_value CHECK ((theme = ANY (ARRAY['light'::text, 'dark'::text, 'system'::text])))
);
ALTER TABLE user_groups ADD COLUMN archived_at timestamptz;
