import os

from playwright.sync_api import sync_playwright
from test_http import Web

c = Web()
try:
    c.setUp()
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
