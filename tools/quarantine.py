"""Rehearse disabled runtime identities and content in a separate disposable DB."""

import hashlib
import json
import os
import sys
from pathlib import Path

import psycopg
from psycopg import sql

from tools.rehearse import ROOT, TABLES


def load(stage_dsn, runtime_dsn, mirror):
    mirror = mirror.resolve(strict=True)
    stats = json.loads((mirror / "COMPLETE.json").read_text())
    with psycopg.connect(stage_dsn) as src, psycopg.connect(runtime_dsn) as dst:
        if not src.info.dbname.startswith(
            "elembra_rehearsal_"
        ) or not dst.info.dbname.startswith("elembra_quarantine_"):
            raise ValueError("use dedicated databases")
        src.execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        src.execute("SET LOCAL search_path=pg_catalog,elembra_stage")
        for table in TABLES:
            if (
                src.execute(
                    sql.SQL("SELECT count(*) FROM {}").format(sql.Identifier(table))
                ).fetchone()[0]
                != stats[table]
            ):
                raise ValueError("staging counts changed")
        if dst.execute(
            "SELECT EXISTS (SELECT 1 FROM pg_namespace WHERE nspname NOT LIKE 'pg_%' AND nspname NOT IN ('information_schema','public')) OR EXISTS(SELECT 1 FROM pg_class WHERE relnamespace='public'::regnamespace)"
        ).fetchone()[0]:
            raise ValueError("destination not empty")
        for migration in sorted((ROOT / "migrations/runtime").glob("*.sql")):
            dst.execute(migration.read_text())
        for tenant, name in src.execute("SELECT id,name FROM tenants"):
            dst.execute(
                "SELECT set_config('elembra.tenant_id',%s,true)", (str(tenant),)
            )
            dst.execute(
                "INSERT INTO elembra.tenants VALUES(%s,%s,false)", (tenant, name)
            )
            for (user,) in src.execute(
                "SELECT id FROM users WHERE tenant_id=%s", (tenant,)
            ):
                dst.execute(
                    """INSERT INTO elembra.accounts(tenant_id,account_id,login,password_hash,active)
                VALUES(%s,%s,%s,'$argon2id$disabled',false)""",
                    (tenant, user, "import-" + user.hex),
                )
            folders = src.execute(
                """WITH RECURSIVE tree AS (
              SELECT id,owner_id,parent_folder_id,name,deleted_at IS NOT NULL AS gone,updated_at,1 AS depth FROM folders
              WHERE tenant_id=%s AND parent_folder_id IS NULL UNION ALL
              SELECT f.id,f.owner_id,f.parent_folder_id,f.name,t.gone OR f.deleted_at IS NOT NULL,f.updated_at,t.depth+1
              FROM folders f JOIN tree t ON t.id=f.parent_folder_id WHERE f.tenant_id=%s)
              SELECT id,owner_id,parent_folder_id,name,gone,updated_at FROM tree ORDER BY depth""",
                (tenant, tenant),
            ).fetchall()
            if (
                len(folders)
                != src.execute(
                    "SELECT count(*) FROM folders WHERE tenant_id=%s", (tenant,)
                ).fetchone()[0]
            ):
                raise ValueError("invalid hierarchy")
            deleted = set()
            for item, owner, parent, label, gone, updated in folders:
                if gone:
                    deleted.add(item)
                dst.execute(
                    "INSERT INTO elembra.items VALUES(%s,%s,%s,%s,%s,'folder',1,%s,%s)",
                    (tenant, item, owner, parent, label, gone, updated),
                )
            with src.cursor(name="files_cursor") as cursor:
                cursor.execute(
                    "SELECT id,owner_id,parent_folder_id,name,current_version,deleted_at IS NOT NULL,modified_at,content_hash,size FROM files WHERE tenant_id=%s",
                    (tenant,),
                )
                for (
                    item,
                    owner,
                    parent,
                    label,
                    rev,
                    gone,
                    updated,
                    current,
                    current_size,
                ) in cursor:
                    kind = "note" if label.lower().endswith(".md") else "file"
                    dst.execute(
                        "INSERT INTO elembra.items VALUES(%s,%s,%s,%s,%s,%s,%s,%s,%s)",
                        (
                            tenant,
                            item,
                            owner,
                            parent,
                            label,
                            kind,
                            rev,
                            gone or parent in deleted,
                            updated,
                        ),
                    )
                    found = False
                    for number, digest, size, created in src.execute(
                        "SELECT version_number,content_hash,size,created_at FROM file_versions WHERE tenant_id=%s AND file_id=%s",
                        (tenant, item),
                    ):
                        path = mirror / str(tenant) / "blobs" / digest
                        if (
                            number > rev
                            or path.resolve(strict=True) != path
                            or size > 16 * 1024 * 1024
                            or path.stat().st_size != size
                        ):
                            raise ValueError("unsupported version or object")
                        data = path.read_bytes()
                        if hashlib.sha256(data).hexdigest() != digest:
                            raise ValueError("digest mismatch")
                        body = None
                        if kind == "note":
                            if size > 1024 * 1024:
                                raise ValueError("oversized note")
                            body = data.decode("utf-8")
                        if number == rev and digest == current and size == current_size:
                            found = True
                        dst.execute(
                            "INSERT INTO elembra.versions VALUES (%s,%s,%s,%s,%s,%s,%s)",
                            (tenant, item, number, digest, size, body, created),
                        )
                    if not found:
                        raise ValueError("version mismatch")
    return {
        "disabled_accounts": stats["users"],
        "files": stats["files"],
        "versions": stats["file_versions"],
    }


if __name__ == "__main__":
    try:
        print(
            json.dumps(
                load(
                    os.environ["TARGET_DSN"],
                    os.environ["QUARANTINE_DSN"],
                    Path(sys.argv[1]),
                )
            )
        )
    except (psycopg.Error, ValueError, OSError, KeyError, IndexError):
        sys.exit(
            "Quarantine import failed. Verify the isolated databases, version limits and mirror."
        )
