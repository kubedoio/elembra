"""Exercise the real binary on loopback with two tenants and a restricted login."""

import http.client
import json
import os
import secrets
import socket
import subprocess
import tempfile
import time
import unittest
import uuid
from datetime import datetime, timedelta, timezone
from pathlib import Path
from urllib.parse import quote

import psycopg
from psycopg import sql


class Web(unittest.TestCase):
    def setUp(self):
        admin = psycopg.connect(os.environ["TEST_DSN"], autocommit=True)
        self.addCleanup(admin.close)
        name = "web_" + uuid.uuid4().hex
        self.db_name = name
        role = "app_" + uuid.uuid4().hex
        pw = secrets.token_hex(24)
        admin.execute(
            sql.SQL("CREATE ROLE {} LOGIN PASSWORD {}").format(
                sql.Identifier(role), sql.Literal(pw)
            )
        )
        self.addCleanup(
            admin.execute, sql.SQL("DROP ROLE {}").format(sql.Identifier(role))
        )
        admin.execute(sql.SQL("CREATE DATABASE {}").format(sql.Identifier(name)))
        self.addCleanup(
            admin.execute, sql.SQL("DROP DATABASE {}").format(sql.Identifier(name))
        )
        with psycopg.connect(os.environ["TEST_DSN"], dbname=name) as db:
            for file in sorted(Path("migrations/runtime").glob("*.sql")):
                db.execute(file.read_text())
            db.execute(
                Path("deploy/runtime.sql")
                .read_text()
                .replace(':"runtime"', sql.Identifier(role).as_string(db))
            )
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            self.port = sock.getsockname()[1]
        binary = (
            Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "debug/elembra-server"
        )
        env = os.environ.copy()
        env.update(
            BIND=f"127.0.0.1:{self.port}",
            ORIGIN=f"http://127.0.0.1:{self.port}",
            LOCAL_BLOBS=tmp.name,
            FACTOR_KEY=secrets.token_hex(32),
        )
        self.origin = env["ORIGIN"]
        host = quote(admin.info.host, safe="")

        def url(user):
            return f"postgresql://{quote(user, safe='')}@localhost/{name}?host={host}&port={admin.info.port}&sslmode=disable"

        env["DATABASE_URL"] = url(admin.info.user)
        self.password = secrets.token_hex(18)

        def provision():
            return subprocess.check_output(
                [binary, "provision", "Example", "manager"],
                text=True,
                input=self.password,
                env=env,
            ).strip()

        self.a, self.b = provision(), provision()
        env.update(DATABASE_URL=url(role), PGPASSWORD=pw)
        self.proc = subprocess.Popen([binary], env=env)
        self.addCleanup(self.stop)
        for _ in range(100):
            if self.proc.poll() is not None:
                self.fail("server stopped")
            try:
                self.call("GET", "/health")
                return
            except ConnectionRefusedError:
                time.sleep(0.05)
        self.fail("server did not start")

    def stop(self):
        self.proc.terminate()
        self.proc.wait(timeout=10)

    def call(self, method, path, body=None, cookie="", status=200, origin=None):
        headers = {"cookie": cookie, "x-elembra": "1", "origin": origin or self.origin}
        if isinstance(body, dict):
            headers["content-type"] = "application/json"
            body = json.dumps(body)
        client = http.client.HTTPConnection("127.0.0.1", self.port, timeout=15)
        try:
            client.request(method, path, body, headers)
            res = client.getresponse()
            data = res.read()
            self.assertEqual(res.status, status, (method, path, res.status))
            if path == "/api/login":
                return res.getheader("set-cookie").split(";")[0]
            if res.getheader("content-type", "").startswith("application/json"):
                return json.loads(data)
            return data
        finally:
            client.close()

    def login(self, tenant, user="manager"):
        return self.call(
            "POST",
            "/api/login",
            {"tenant": tenant, "username": user, "password": self.password},
        )

    def test_workspace(self):
        self.call("GET", "/api/items", status=401)
        self.call("GET", "/api/items", status=403, origin="https://invalid.example")
        owner = self.login(self.a)
        outside = self.login(self.b)
        self.call(
            "POST",
            "/api/members",
            {"username": "reader", "password": self.password},
            owner,
        )
        reader = self.login(self.a, "reader")
        folder = self.call("POST", "/api/items?kind=folder&name=Work", b"", owner)["id"]
        note = self.call(
            "POST",
            f"/api/items?kind=note&name=Plan.md&parent={folder}",
            b"original",
            owner,
        )["id"]
        item = "/api/items/" + note
        self.call("PATCH", "/api/items/" + folder, {"action": "trash"}, owner, 409)
        self.call("GET", item, None, outside, 404)
        self.call("GET", item, None, reader, 404)
        self.call("PUT", item + "?revision=1", b"new text", owner)
        self.call("PUT", item + "?revision=1", b"stale", owner, 409)
        self.assertEqual(
            self.call("GET", item + "?revision=1", None, owner), b"original"
        )
        self.assertEqual(len(self.call("GET", item + "/history", None, owner)), 2)
        search = "/api/items?q=text"
        self.assertFalse(self.call("GET", search, None, reader)["items"])
        self.call(
            "POST", item + "/shares", {"public": False, "recipient": "reader"}, owner
        )
        self.assertEqual(self.call("GET", search, None, reader)["items"][0]["id"], note)
        self.assertEqual(self.call("GET", item, None, reader), b"new text")
        self.call("GET", item + "?revision=1", None, reader, 404)
        self.call("PUT", item + "?revision=2", b"denied", reader, 404)
        link = self.call("POST", item + "/shares", {"public": True}, owner)["link"]
        public = {"tenant": self.a, "token": link.split(".")[-1]}
        self.assertEqual(self.call("POST", "/api/public", public), b"new text")
        self.call("DELETE", item + "/shares", None, owner, 204)
        self.call("POST", "/api/public", public, status=404)
        self.call("GET", item, None, reader, 404)
        self.call("PATCH", item, {"action": "trash"}, owner)
        self.call("GET", item, None, owner, 404)
        self.call("PATCH", item, {"action": "restore"}, owner)
        self.call("PATCH", item, {"action": "move", "parent": None}, owner)
        self.call("PATCH", item, {"action": "rename", "name": "Saved.md"}, owner)
        self.assertEqual(self.call("GET", item, None, owner), b"new text")
        payload = bytes(range(256))
        file = self.call("POST", "/api/items?kind=file&name=data.bin", payload, owner)[
            "id"
        ]
        self.assertEqual(self.call("GET", "/api/items/" + file, None, owner), payload)
        for obj in (self.root / self.a / "blobs").iterdir():
            if obj.read_bytes() == payload:
                obj.write_bytes(b"changed")
        self.call("GET", "/api/items/" + file, None, owner, 503)
        self.call("POST", "/api/logout", None, owner, 204)
        self.call("GET", "/api/items", None, owner, 401)

    def test_group_and_password_links(self):
        owner = self.login(self.a)
        outside = self.login(self.b)
        self.call(
            "POST",
            "/api/members",
            {"username": "guest", "password": self.password},
            owner,
        )
        guest = self.login(self.a, "guest")
        item = (
            "/api/items/"
            + self.call(
                "POST", "/api/items?kind=note&name=Private.md", b"team plan", owner
            )["id"]
        )
        group = {"group": "Ops", "username": "guest", "remove": False}
        self.call("POST", "/api/groups", group, guest, 403)
        self.call("POST", "/api/groups", group, owner, 204)
        self.call("POST", item + "/shares", {"public": False, "group": "ops"}, owner)
        self.assertEqual(self.call("GET", item, None, guest), b"team plan")
        self.assertEqual(
            len(self.call("GET", "/api/items?q=team", None, guest)["items"]), 1
        )
        self.call("GET", item, None, outside, 404)
        self.call("POST", "/api/groups", {**group, "remove": True}, owner, 204)
        self.call("GET", item, None, guest, 404)
        self.assertFalse(self.call("GET", "/api/items?q=team", None, guest)["items"])
        self.call(
            "POST", item + "/shares", {"public": True, "password": "short"}, owner, 400
        )
        grant = {"public": True, "password": secrets.token_hex(18)}
        link = self.call("POST", item + "/shares", grant, owner)["link"]
        self.assertIn("#locked=", link)
        access = {"tenant": self.a, "token": link.split(".")[-1]}
        self.call("POST", "/api/public", access, status=404)
        self.assertEqual(
            self.call("POST", "/api/public", {**access, "password": grant["password"]}),
            b"team plan",
        )
        for _ in range(5):
            self.call(
                "POST", "/api/public", {**access, "password": "wrong"}, status=404
            )
        self.call(
            "POST", "/api/public", {**access, "password": grant["password"]}, status=404
        )

    def test_individual_share_management_and_expiration(self):
        owner = self.login(self.a)
        outside = self.login(self.b)
        self.call(
            "POST",
            "/api/members",
            {"username": "reader", "password": self.password},
            owner,
        )
        reader = self.login(self.a, "reader")
        note = self.call(
            "POST", "/api/items?kind=note&name=Manage.md", b"share", owner
        )["id"]
        item = f"/api/items/{note}"

        for days in (0, 31):
            self.call(
                "POST",
                item + "/shares",
                {"public": True, "expires_in_days": days},
                owner,
                400,
            )
        self.call(
            "POST",
            item + "/shares",
            {"public": False, "recipient": "reader", "expires_in_days": 14},
            owner,
        )
        link = self.call("POST", item + "/shares", {"public": True}, owner)["link"]
        access = {"tenant": self.a, "token": link.split(".")[-1]}
        expired_link = self.call(
            "POST", item + "/shares", {"public": True}, owner
        )

        with psycopg.connect(os.environ["TEST_DSN"], dbname=self.db_name) as db:
            db.execute(
                "UPDATE elembra.grants SET expires_at=clock_timestamp()-interval '1 second' WHERE tenant_id=%s AND id=%s",
                (self.a, expired_link["id"]),
            )
        grants = self.call("GET", item + "/shares", None, owner)["grants"]
        self.assertEqual(len(grants), 3)
        recipient = next(grant for grant in grants if grant["kind"] == "recipient")
        public = next(
            grant
            for grant in grants
            if grant["kind"] == "public" and grant["id"] != expired_link["id"]
        )
        now = datetime.now(timezone.utc)
        custom = datetime.fromisoformat(recipient["expires_at"]).astimezone(timezone.utc)
        default = datetime.fromisoformat(public["expires_at"]).astimezone(timezone.utc)
        self.assertGreater(custom - now, timedelta(days=13, hours=23))
        self.assertLess(custom - now, timedelta(days=14, minutes=1))
        self.assertGreater(default - now, timedelta(days=6, hours=23))
        self.assertLess(default - now, timedelta(days=7, minutes=1))
        expired = next(grant for grant in grants if grant["id"] == expired_link["id"])
        self.assertTrue(expired["expired"])
        self.call(
            "POST",
            "/api/public",
            {"tenant": self.a, "token": expired_link["link"].split(".")[-1]},
            status=404,
        )
        self.call("GET", item + "/shares", None, reader, 404)
        self.call(
            "DELETE", item + "/shares/" + recipient["id"], None, outside, 404
        )
        self.assertEqual(len(self.call("GET", item + "/shares", None, owner)["grants"]), 3)

        self.call("DELETE", item + "/shares/" + public["id"], None, owner, 204)
        self.call("POST", "/api/public", access, status=404)
        self.assertCountEqual(
            [grant["id"] for grant in self.call("GET", item + "/shares", None, owner)["grants"]],
            [recipient["id"], expired_link["id"]],
        )
        self.assertEqual(self.call("GET", item, None, reader), b"share")
