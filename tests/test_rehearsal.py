"""Use only a disposable local PostgreSQL cluster with CREATEDB privileges."""

import hashlib
import os
import tempfile
import unittest
import uuid
from pathlib import Path

import psycopg
from psycopg import sql

from tools.rehearse import ROOT, rehearse


class Rehearsal(unittest.TestCase):
    def setUp(self):
        admin = psycopg.connect(os.environ["TEST_DSN"], autocommit=True)
        self.addCleanup(admin.close)

        def create(prefix):
            name = prefix + uuid.uuid4().hex
            admin.execute(sql.SQL("CREATE DATABASE {}").format(sql.Identifier(name)))
            self.addCleanup(
                admin.execute, sql.SQL("DROP DATABASE {}").format(sql.Identifier(name))
            )
            return psycopg.conninfo.make_conninfo(os.environ["TEST_DSN"], dbname=name)

        self.create = create
        self.source = create("snapshot_")
        self.target = create("elembra_rehearsal_")
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.out = Path(temp.name) / "out"
        self.blobs = Path(temp.name) / "blobs"
        self.blobs.mkdir()
        t, u, f, folder, group = [uuid.uuid4() for _ in range(5)]
        with psycopg.connect(self.source) as db:
            schema = (ROOT / "tests/source.sql").read_text()
            db.execute(schema)
            db.execute("INSERT INTO tenants(id,name) VALUES (%s,'test')", (t,))
            db.execute(
                """INSERT INTO users(id,tenant_id,username,email,password_hash,display_name,storage_quota)
                        VALUES (%s,%s,'one','a@example.invalid','discard','One',4096)""",
                (u, t),
            )
            db.execute(
                "INSERT INTO user_groups(id,tenant_id,name) VALUES (%s,%s,'team')",
                (group, t),
            )
            db.execute(
                "INSERT INTO group_members(group_id,user_id) VALUES (%s,%s)", (group, u)
            )
            db.execute(
                """INSERT INTO folders(id,tenant_id,name,path,owner_id)
                        VALUES (%s,%s,'Notes','/Notes',%s)""",
                (folder, t, u),
            )
            for number, body in [(2, b"# Markdown"), (1, b"previous")]:
                digest = hashlib.sha256(body).hexdigest()
                (self.blobs / digest).write_bytes(body)
                if number == 2:
                    db.execute(
                        """INSERT INTO files(id,tenant_id,name,path,owner_id,parent_folder_id,
                        current_version,content_hash,storage_key,size,mime_type,deleted_at)
                        VALUES (%s,%s,'a.md','/Notes/a.md',%s,%s,2,%s,%s,%s,'text/markdown',now())""",
                        (f, t, u, folder, digest, "blobs/" + digest, len(body)),
                    )
                db.execute(
                    """INSERT INTO file_versions(id,tenant_id,file_id,version_number,
                        content_hash,storage_key,size,created_by)
                        VALUES (gen_random_uuid(),%s,%s,%s,%s,%s,%s,%s)""",
                    (t, f, number, digest, "blobs/" + digest, len(body), u),
                )
            db.execute(
                """INSERT INTO shares(id,tenant_id,file_id,created_by,permissions,
                       share_token,password_hash,revoked_at)
                       VALUES (gen_random_uuid(),%s,%s,%s,'View','discard','discard',now())""",
                (t, f, u),
            )
        self.tenant = t

    def run_copy(self):
        return rehearse(self.source, self.target, self.blobs, self.out)

    def rejected(self):
        with self.assertRaises((ValueError, psycopg.IntegrityError)):
            self.run_copy()
        self.assertFalse((self.out / "COMPLETE.json").exists())
        with psycopg.connect(self.target) as db:
            self.assertIsNone(
                db.execute("SELECT to_regnamespace('elembra_stage')").fetchone()[0]
            )

    def change(self, statement):
        with psycopg.connect(self.source) as db:
            db.execute(statement)

    def test_roundtrip(self):
        stats = self.run_copy()
        self.assertEqual(stats["verified_objects"], 2)
        self.assertTrue((self.out / "COMPLETE.json").is_file())
        self.assertEqual(
            {p.read_bytes() for p in (self.out / str(self.tenant) / "blobs").iterdir()},
            {b"# Markdown", b"previous"},
        )
        with psycopg.connect(self.target) as db:
            db.execute("SET search_path=elembra_stage")
            self.assertEqual(
                db.execute("SELECT name,deleted_at IS NOT NULL FROM files").fetchone(),
                ("a.md", True),
            )
            self.assertEqual(
                db.execute(
                    "SELECT was_public,was_protected,revoked_at IS NOT NULL FROM shares"
                ).fetchone(),
                (True, True, True),
            )
            self.assertEqual(
                db.execute("""SELECT count(*) FROM information_schema.columns
                WHERE table_schema='elembra_stage' AND column_name IN ('password_hash','share_token')""").fetchone(),
                (0,),
            )
        with self.assertRaises(ValueError):
            self.run_copy()
        with psycopg.connect(self.source) as db:
            self.assertEqual(
                db.execute("SELECT share_token FROM shares").fetchone(), ("discard",)
            )

    def test_corruption(self):
        next(self.blobs.iterdir()).write_bytes(b"changed")
        self.rejected()

    def test_cross_tenant(self):
        self.change("UPDATE files SET tenant_id=gen_random_uuid()")
        self.rejected()

    def test_cycle(self):
        self.change("UPDATE folders SET parent_folder_id=id")
        self.rejected()

    def test_missing_version(self):
        self.change("DELETE FROM file_versions WHERE version_number=2")
        self.rejected()

    def test_missing_blob(self):
        next(self.blobs.iterdir()).unlink()
        self.rejected()

    def test_invalid_key(self):
        self.change("UPDATE file_versions SET storage_key='invalid'")
        self.rejected()

    def test_nonempty(self):
        with psycopg.connect(self.target) as db:
            db.execute("CREATE TABLE existing(id int)")
        self.rejected()

    def test_existing_output(self):
        self.out.mkdir()
        (self.out / "keep").write_text("unchanged")
        self.rejected()
        self.assertEqual((self.out / "keep").read_text(), "unchanged")

    def test_same_database(self):
        with self.assertRaises(ValueError):
            rehearse(self.source, self.source, self.blobs, self.out)
        self.assertFalse(self.out.exists())

    def test_two_tenants_share_content_without_sharing_keys(self):
        t, u, f = [uuid.uuid4() for _ in range(3)]
        with psycopg.connect(self.source) as db:
            db.execute("INSERT INTO tenants(id,name) VALUES (%s,'second')", (t,))
            db.execute(
                """INSERT INTO users(id,tenant_id,username,email,password_hash,display_name,storage_quota)
                        VALUES (%s,%s,'two','b@example.invalid','discard','Two',4096)""",
                (u, t),
            )
            db.execute(
                """INSERT INTO files(id,tenant_id,name,path,owner_id,current_version,
                        content_hash,storage_key,size,mime_type)
                        SELECT %s,%s,name,path,%s,1,content_hash,storage_key,size,mime_type FROM files""",
                (f, t, u),
            )
            db.execute(
                """INSERT INTO file_versions(id,tenant_id,file_id,version_number,
                        content_hash,storage_key,size,created_by)
                        SELECT gen_random_uuid(),%s,%s,1,content_hash,storage_key,size,%s
                        FROM file_versions WHERE version_number=2""",
                (t, f, u),
            )
        self.assertEqual(self.run_copy()["verified_objects"], 3)
        digest = hashlib.sha256(b"# Markdown").hexdigest()
        for tenant in [t, self.tenant]:
            self.assertEqual(
                (self.out / str(tenant) / "blobs" / digest).read_bytes(), b"# Markdown"
            )

    def test_quarantine_and_restore(self):
        import shutil
        import subprocess

        from tools.quarantine import load

        self.run_copy()
        dest = self.create("elembra_quarantine_")
        stats = load(self.target, dest, self.out)
        self.assertEqual(stats, {"disabled_accounts": 1, "files": 1, "versions": 2})
        restored = self.create("restore_")
        dump = self.out.parent / "backup.dump"
        copy = self.out.parent / "snapshot"
        shutil.copytree(self.out, copy)

        def run(tool, dsn, *args):
            env = os.environ.copy()
            for k, v in psycopg.conninfo.conninfo_to_dict(dsn).items():
                env["PGDATABASE" if k == "dbname" else "PG" + k.upper()] = v
            subprocess.run([tool, *args], env=env, check=True)

        run("pg_dump", dest, "-Fc", "--no-owner", "--no-acl", "-f", str(dump))
        run(
            "pg_restore",
            restored,
            "--exit-on-error",
            "--single-transaction",
            "--no-owner",
            "--no-acl",
            "-d",
            psycopg.conninfo.conninfo_to_dict(restored)["dbname"],
            str(dump),
        )
        with psycopg.connect(restored) as db:
            db.execute(
                "SELECT set_config('elembra.tenant_id',%s,true)", (str(self.tenant),)
            )
            self.assertEqual(
                db.execute("SELECT active,role FROM elembra.accounts").fetchall(),
                [(False, "member")],
            )
            self.assertEqual(
                db.execute("SELECT count(*) FROM elembra.grants").fetchone(), (0,)
            )
            self.assertEqual(
                db.execute(
                    "SELECT name,trashed FROM elembra.items WHERE kind='note'"
                ).fetchone(),
                ("a.md", True),
            )
            rows = db.execute(
                "SELECT hash,body FROM elembra.versions ORDER BY revision"
            ).fetchall()
            self.assertEqual([body for _, body in rows], ["previous", "# Markdown"])
            for digest, body in rows:
                self.assertEqual(
                    (copy / str(self.tenant) / "blobs" / digest).read_bytes(),
                    body.encode(),
                )

    def test_quarantine_rechecks_mirror(self):
        from tools.quarantine import load

        self.run_copy()
        dest = self.create("elembra_quarantine_")
        next((self.out / str(self.tenant) / "blobs").iterdir()).write_bytes(b"damaged")
        with self.assertRaises(ValueError):
            load(self.target, dest, self.out)
        with psycopg.connect(dest) as db:
            self.assertIsNone(
                db.execute("SELECT to_regnamespace('elembra')").fetchone()[0]
            )
