export function draftKey(tenant, username, id) {
  return `elembra.draft.${encodeURIComponent(tenant)}.${encodeURIComponent(username)}.${id}`;
}

export function readDraft(storage, key, revision, original) {
  try {
    const saved = JSON.parse(storage.getItem(key));
    return saved?.revision === revision && saved.original === original && typeof saved.draft === "string" && saved.draft !== original
      ? saved.draft
      : null;
  } catch {
    return null;
  }
}

export function writeDraft(storage, key, revision, original, draft) {
  try {
    if (draft === original) storage.removeItem(key);
    else storage.setItem(key, JSON.stringify({ revision, original, draft }));
    return true;
  } catch {
    return false;
  }
}
