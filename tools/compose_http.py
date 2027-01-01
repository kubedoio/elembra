"""Check the disposable compose deployment using only synthetic credentials."""

import http.client
import json
import os
import sys
import time
import uuid

base = "127.0.0.1:8080"
headers = {"X-Elembra": "1", "Origin": "http://" + base}
for attempt in range(60):
    try:
        conn = http.client.HTTPConnection(base, timeout=3)
        conn.request("GET", "/health")
        if conn.getresponse().read() == b"ok":
            break
    except OSError:
        pass
    finally:
        conn.close()
    time.sleep(1)
else:
    sys.exit("Preview failed readiness check")


def request(method, path, body=None):
    client = http.client.HTTPConnection(base, timeout=10)
    try:
        client.request(method, path, body, headers)
        res = client.getresponse()
        if res.status != 200:
            sys.exit(f"{path} returned {res.status}")
        if path == "/api/login":
            headers["Cookie"] = res.getheader("set-cookie").split(";")[0]
        return res.read()
    finally:
        client.close()


if b"Elembra" not in request("GET", "/"):
    sys.exit("Missing web application")
headers["Content-Type"] = "application/json"
request(
    "POST",
    "/api/login",
    json.dumps(
        {
            "tenant": str(uuid.UUID(os.environ["tenant"].strip())),
            "username": "owner",
            "password": os.environ["password"],
        }
    ),
)
headers["Content-Type"] = "text/plain"
content = b"# Persistence check"
if sys.argv[1] == "create":
    request("POST", "/api/items?kind=note&name=check.md", content)
items = json.loads(request("GET", "/api/items"))["items"]
if len(items) != 1 or request("GET", "/api/items/" + items[0]["id"]) != content:
    sys.exit("Workspace read-back failed")
print("Compose data verified")
