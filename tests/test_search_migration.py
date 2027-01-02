"""Verify search backfill while migrations run as a forced-RLS table owner."""

import os
import unittest
import uuid
from pathlib import Path

import psycopg
from psycopg import sql


class SearchMigration(unittest.TestCase):
    def test_backfill_with_forced_rls(self):
        admin = psycopg.connect(os.environ["TEST_DSN"], autocommit=True)
        self.addCleanup(admin.close)
        key = uuid.uuid4().hex
        role, database = "search_owner_" + key, "search_test_" + key
        user, dbname = sql.Identifier(role), sql.Identifier(database)
        admin.execute(sql.SQL("CREATE ROLE {} NOLOGIN").format(user))
        self.addCleanup(admin.execute, sql.SQL("DROP ROLE {}").format(user))
        admin.execute(sql.SQL("CREATE DATABASE {} OWNER {}").format(dbname, user))
        self.addCleanup(
            admin.execute, sql.SQL("DROP DATABASE {}").format(dbname)
        )

        tenant, account, item, folder = (uuid.uuid4() for _ in range(4))
        with psycopg.connect(os.environ["TEST_DSN"], dbname=database) as db:
            db.execute(sql.SQL("SET ROLE {}").format(user))
            for path in sorted(Path("migrations/runtime").glob("000[1-4]_*.sql")):
                db.execute(path.read_text())
            db.execute("SELECT set_config('elembra.tenant_id',%s,true)", (str(tenant),))
            db.execute("INSERT INTO elembra.tenants(tenant_id,name) VALUES(%s,'Legacy')", (tenant,))
            db.execute(
                "INSERT INTO elembra.accounts(tenant_id,account_id,login,password_hash) VALUES(%s,%s,'owner','$argon2id$legacy')",
                (tenant, account),
            )
            db.execute(
                "INSERT INTO elembra.items(tenant_id,id,owner_id,name,kind,revision) VALUES(%s,%s,%s,'Legacy.md','note',1)",
                (tenant, item, account),
            )
            db.execute(
                "INSERT INTO elembra.versions(tenant_id,item,revision,hash,size,body) VALUES(%s,%s,1,%s,13,'legacy search')",
                (tenant, item, "0" * 64),
            )
            db.execute(
                "INSERT INTO elembra.items(tenant_id,id,owner_id,name,kind,revision) VALUES(%s,%s,%s,'Legacy Folder','folder',1)",
                (tenant, folder, account),
            )
            db.execute(Path("migrations/runtime/0005_search.sql").read_text())
            self.assertEqual(
                db.execute(
                    "SELECT search_vector @@ plainto_tsquery('simple','legacy search') FROM elembra.items WHERE tenant_id=%s AND id=%s",
                    (tenant, item),
                ).fetchone(),
                (True,),
            )
            self.assertEqual(
                db.execute(
                    "SELECT search_vector @@ plainto_tsquery('simple','legacy') FROM elembra.items WHERE tenant_id=%s AND id=%s",
                    (tenant, item),
                ).fetchone(),
                (True,),
            )
            self.assertEqual(
                db.execute(
                    "SELECT search_vector @@ plainto_tsquery('simple','folder') FROM elembra.items WHERE tenant_id=%s AND id=%s",
                    (tenant, folder),
                ).fetchone(),
                (True,),
            )
