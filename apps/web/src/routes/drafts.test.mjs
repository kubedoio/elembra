import assert from "node:assert/strict";
import test from "node:test";
import { draftKey, readDraft, writeDraft } from "./drafts.js";

test("drafts recover only for the same user, revision, and server content", () => {
  const data = new Map();
  const storage = {
    getItem: (key) => data.get(key) ?? null,
    setItem: (key, value) => data.set(key, value),
    removeItem: (key) => data.delete(key),
  };
  const key = draftKey("team one", "ada", "item-1");
  assert.notEqual(key, draftKey("team one", "grace", "item-1"));
  assert.equal(writeDraft(storage, key, 3, "server text", "local edit"), true);
  assert.equal(readDraft(storage, key, 3, "server text"), "local edit");
  assert.equal(readDraft(storage, key, 4, "server text"), null);
  assert.equal(readDraft(storage, key, 3, "new server text"), null);
  assert.equal(writeDraft(storage, key, 3, "server text", "server text"), true);
  assert.equal(readDraft(storage, key, 3, "server text"), null);
});
