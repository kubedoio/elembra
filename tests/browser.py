import os

from playwright.sync_api import sync_playwright
from test_http import Web

c = Web()
try:
    c.setUp()
    c.call(
        "POST",
        "/api/members",
        {"username": "reader", "password": c.password},
        c.login(c.a),
    )
    with sync_playwright() as pw:
        b = pw.chromium.launch(executable_path=os.environ.get("CHROME_BIN"))
        p = b.new_page(viewport={"width": 1200, "height": 760})
        p.set_default_timeout(10000)
        errors = []
        p.on("pageerror", lambda e: errors.append(e))
        p.goto(c.origin)
        p.get_by_label("Workspace ID").fill(c.a)
        p.get_by_label("Username").fill("manager")
        p.get_by_label("Password").fill(c.password)
        p.get_by_role("button", name="Sign in", exact=True).click()
        p.get_by_role("button", name="New note").click()
        p.get_by_label("Name", exact=True).fill("First note")
        p.get_by_role("dialog").get_by_role("button", name="New note").click()
        p.get_by_label("Markdown").fill("# Elembra\nSaved text")
        p.get_by_role("button", name="Save", exact=True).click()
        p.get_by_text("Revision 2").wait_for()
        p.get_by_role("button", name="Back").click()
        p.get_by_text("First note.md").wait_for()
        p.reload()
        p.get_by_text("First note.md").click()
        assert p.get_by_label("Markdown").input_value().endswith("Saved text")
        p.get_by_role("button", name="Back").click()
        p.get_by_title("Share").click()
        p.get_by_label("Optional link password").fill(c.password)
        p.get_by_role("button", name="Create public link", exact=False).click()
        p.get_by_label("Public link", exact=True).wait_for()
        link = p.get_by_label("Public link", exact=True).input_value()
        p.get_by_text("Password protected link", exact=False).wait_for()
        p.get_by_label("Username", exact=True).fill("reader")
        p.get_by_role("button", name="Share read-only", exact=True).click()
        p.get_by_role("dialog").wait_for(state="hidden")
        recipient = b.new_page()
        recipient.set_default_timeout(10000)
        recipient.goto(link)
        recipient.get_by_label("Link password", exact=True).fill(c.password)
        with recipient.expect_download() as downloaded:
            recipient.get_by_role("button", name="Download").click()
        assert downloaded.value.path().read_text().endswith("Saved text")
        recipient.close()
        p.reload()
        p.get_by_title("Share").click()
        revokers = p.get_by_role("button", name="Revoke share with public")
        revokers.first.wait_for()
        assert revokers.count() == 1
        member_revoker = p.get_by_role("button", name="Revoke share with reader")
        assert member_revoker.count() == 1
        revokers.click()
        revokers.first.wait_for(state="detached")
        assert revokers.count() == 0
        assert member_revoker.count() == 1
        p.get_by_role("button", name="Close", exact=True).click()
        p.get_by_title("Move to trash").click()
        p.get_by_role("button", name="Trash", exact=True).click()
        p.get_by_role("button", name="Restore", exact=True).click()
        p.get_by_role("button", name="Files", exact=True).click()
        p.get_by_text("First note.md").wait_for()
        p.set_viewport_size({"width": 375, "height": 780})
        assert p.evaluate("document.documentElement.scrollWidth <= 375")
        assert not errors, errors
        b.close()
        print("Browser journey passed")
finally:
    c.doCleanups()
