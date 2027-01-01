"""Offline rehearsal only. Never connect this tool to a live deployment."""

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

import psycopg
from psycopg import sql

ROOT = Path(__file__).resolve().parents[1]
TABLES = (
    "tenants",
    "users",
    "user_groups",
    "group_members",
    "folders",
    "files",
    "file_versions",
    "shares",
)
EXPRESSIONS = {
    (
        "group_members",
        "tenant_id",
    ): "(SELECT tenant_id FROM public.user_groups g WHERE g.id=s.group_id)",
    ("shares", "was_public"): "s.share_token IS NOT NULL",
    ("shares", "was_protected"): "s.password_hash IS NOT NULL",
}


def transfer(src, dst, table):
    # The reviewed DDL is the field allowlist. Never copy entire source rows.
    cols = dst.execute(
        """SELECT column_name FROM information_schema.columns
        WHERE table_schema='elembra_stage' AND table_name=%s ORDER BY ordinal_position""",
        (table,),
    ).fetchall()
    fields = [
        sql.SQL(EXPRESSIONS[table, c])
        if (table, c) in EXPRESSIONS
        else sql.Identifier("s", c)
        for (c,) in cols
    ]
    query = sql.SQL("SELECT {} FROM public.{} s").format(
        sql.SQL(", ").join(fields), sql.Identifier(table)
    )
    n = 0
    with src.cursor(name="snapshot") as rows, dst.cursor() as cur:
        rows.execute(query)
        with cur.copy(
            sql.SQL("COPY elembra_stage.{} FROM STDIN").format(sql.Identifier(table))
        ) as out:
            for row in rows:
                out.write_row(row)
                n += 1
    count = dst.execute(
        sql.SQL("SELECT count(*) FROM elembra_stage.{}").format(sql.Identifier(table))
    ).fetchone()[0]
    if n != count:
        raise ValueError("count mismatch")
    return n


def validate(dst):
    dst.execute("SET CONSTRAINTS ALL IMMEDIATE")
    if dst.execute("""WITH RECURSIVE tree(id) AS (
        SELECT id FROM folders WHERE parent_folder_id IS NULL UNION ALL
        SELECT f.id FROM folders f JOIN tree t ON t.id=f.parent_folder_id)
        SELECT (SELECT count(*) FROM tree) <> (SELECT count(*) FROM folders)""").fetchone()[
        0
    ]:
        raise ValueError("invalid hierarchy")
    if dst.execute("""SELECT 1 FROM files f WHERE NOT EXISTS (
        SELECT 1 FROM file_versions v WHERE v.file_id=f.id
        AND v.version_number=f.current_version AND v.size=f.size
        AND v.content_hash=f.content_hash) LIMIT 1""").fetchone():
        raise ValueError("invalid current version")


def mirror(dst, source, output):
    count = 0
    with dst.cursor(name="objects") as rows:
        rows.execute("SELECT DISTINCT tenant_id, content_hash, size FROM file_versions")
        for tenant, digest, size in rows:
            path = source / digest
            if path.is_symlink() or not path.is_file():
                raise ValueError("missing or unsafe object")
            folder = output / str(tenant) / "blobs"
            folder.mkdir(parents=True, exist_ok=True)
            target = folder / digest
            with path.open("rb") as inp, target.open("xb") as out:
                while chunk := inp.read(1024 * 1024):
                    out.write(chunk)
            with target.open("rb") as saved:
                if (
                    target.stat().st_size != size
                    or hashlib.file_digest(saved, "sha256").hexdigest() != digest
                ):
                    raise ValueError("object verification failed")
            count += 1
    return count


def rehearse(source_dsn, target_dsn, blobs, output):
    blobs = blobs.resolve(strict=True)
    if output.is_symlink():
        raise ValueError("use a fresh directory")
    output = output.resolve()
    if not blobs.is_dir() or output.is_relative_to(blobs) or output.exists():
        raise ValueError("use a fresh external output directory")
    with psycopg.connect(source_dsn) as src, psycopg.connect(target_dsn) as dst:
        src.execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        src.execute("SET LOCAL row_security=off")
        src.execute("SET LOCAL search_path=pg_catalog")
        if (
            not dst.info.dbname.startswith("elembra_rehearsal_")
            or src.info.dbname == dst.info.dbname
        ):
            raise ValueError("dedicated rehearsal database required")
        if dst.execute("""SELECT 1 FROM pg_namespace WHERE nspname NOT LIKE 'pg_%'
                AND nspname NOT IN ('information_schema','public')
                UNION ALL SELECT 1 FROM pg_class WHERE relnamespace='public'::regnamespace
                LIMIT 1""").fetchone():
            raise ValueError("nonempty destination")
        dst.execute((ROOT / "migrations/001_rehearsal.sql").read_text())
        stats = {table: transfer(src, dst, table) for table in TABLES}
        validate(dst)
        output.mkdir(mode=0o700)
        stats["verified_objects"] = mirror(dst, blobs, output)
    # Consumers must ignore incomplete directories, including after interrupted commit.
    marker = output / ".pending"
    marker.write_text(json.dumps(stats, sort_keys=True))
    marker.rename(output / "COMPLETE.json")
    return stats


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("blobs", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        print(
            json.dumps(
                rehearse(
                    os.environ["SOURCE_DSN"],
                    os.environ["TARGET_DSN"],
                    args.blobs,
                    args.output,
                )
            )
        )
    except (psycopg.Error, ValueError, OSError, KeyError) as error:
        print(
            f"Rehearsal failed ({type(error).__name__}). Check snapshots and use fresh targets.",
            file=sys.stderr,
        )
        sys.exit(1)
