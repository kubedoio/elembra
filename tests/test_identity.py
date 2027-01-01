"""Run Rust integration checks against a disposable database and restricted role."""

import os
import subprocess
import unittest
import uuid
from pathlib import Path

import psycopg
from psycopg import sql


class Identity(unittest.TestCase):
    def test_identity(self):
        admin = psycopg.connect(os.environ["TEST_DSN"], autocommit=True)
        self.addCleanup(admin.close)
        key = uuid.uuid4().hex
        name, role = "identity_test_" + key, "runtime_" + key
        user = sql.Identifier(role)
        database = sql.Identifier(name)
        admin.execute(sql.SQL("CREATE ROLE {} NOLOGIN").format(user))
        self.addCleanup(admin.execute, sql.SQL("DROP ROLE {}").format(user))
        admin.execute(sql.SQL("CREATE DATABASE {}").format(database))
        self.addCleanup(admin.execute, sql.SQL("DROP DATABASE {}").format(database))
        with psycopg.connect(os.environ["TEST_DSN"], dbname=name) as db:
            db.execute(Path("migrations/runtime/0001_identity.sql").read_text())
            db.execute(
                sql.SQL("""
                GRANT USAGE ON SCHEMA elembra TO {0};
                GRANT SELECT ON ALL TABLES IN SCHEMA elembra TO {0};
                GRANT UPDATE (name) ON elembra.tenants TO {0};
                GRANT INSERT (tenant_id, account_id, login, password_hash),
                      UPDATE (active,failures,locked_until) ON elembra.accounts TO {0};
                GRANT INSERT (tenant_id,account_id,digest), UPDATE (revoked_at)
                      ON elembra.sessions TO {0};
                """).format(user)
            )
        env = os.environ.copy()
        for k, v in admin.info.get_parameters().items():
            if k in ("host", "port", "user"):
                env["PG" + k.upper()] = v
        env.update(PGDATABASE=name, TEST_ROLE=role, PGUSER=admin.info.user)
        subprocess.run(
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "elembra-identity",
                "--test",
                "database",
                "--",
                "--ignored",
            ],
            env=env,
            check=True,
        )
