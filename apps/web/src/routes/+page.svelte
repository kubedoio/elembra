<script>
  import { onMount, tick } from "svelte";
  import Folder from "@lucide/svelte/icons/folder";
  import File from "@lucide/svelte/icons/file";
  import FileText from "@lucide/svelte/icons/file-text";
  import Users from "@lucide/svelte/icons/users";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import Search from "@lucide/svelte/icons/search";
  import Upload from "@lucide/svelte/icons/upload";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import Plus from "@lucide/svelte/icons/plus";
  import LogOut from "@lucide/svelte/icons/log-out";
  import Download from "@lucide/svelte/icons/download";
  import History from "@lucide/svelte/icons/history";
  import Share2 from "@lucide/svelte/icons/share-2";
  import Pencil from "@lucide/svelte/icons/pencil";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import X from "@lucide/svelte/icons/x";
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import FolderInput from "@lucide/svelte/icons/folder-input";
  import UserPlus from "@lucide/svelte/icons/user-plus";
  import { clearDraft, draftKey, readDraft, writeDraft } from "./drafts.js";
  import "./workspace.css";
  let shared = null,
    linkPassword = "",
    shareType = "recipient",
    remove = false;
  async function getShared() {
    const resp = await api("public", "POST", {
      ...shared,
      password: linkPassword,
    });
    const hex = resp.headers.get("x-name-hex");
    const name = new TextDecoder().decode(
      Uint8Array.from(hex.match(/../g), (n) => parseInt(n, 16)),
    );
    download(await resp.blob(), name);
    linkPassword = "";
  }
  let sso = false,
    template = "Blank";
  const templates = {
    Blank: "",
    Meeting: "# Meeting\n\n## Agenda\n\n## Decisions\n\n## Actions\n- [ ] ",
    Decision: "# Decision\n\n## Context\n\n## Decision\n\n## Consequences\n",
    Daily: "# Daily note\n\n## Progress\n\n## Priorities\n- [ ] ",
  };
  let ready = false,
    me,
    tenant = "",
    username = "",
    password = "",
    code = "",
    err = "",
    busy = false;
  let items = [],
    folder = null,
    tab = "Files",
    query = "",
    selected = null,
    draft = "",
    original = "",
    modal,
    action = "",
    value = "",
    link = "",
    versions = [],
    upload,
    person = "",
    secret = "";
  let recoveryMessage = "",
    staleRecovery = false,
    recoveryTimer;
  const sections = [
    ["Files", Folder],
    ["Notes", FileText],
    ["Shared", Users],
    ["Trash", Trash2],
  ];
  $: shown = items.filter((i) =>
    query
      ? !i.trashed
      : tab === "Trash"
        ? i.trashed
        : !i.trashed &&
          (tab === "Notes"
            ? i.kind === "note"
            : tab === "Shared"
              ? i.shared
              : (i.owned && i.parent === folder?.id) ||
                (i.owned && !i.parent && !folder)),
  );
  $: title = query ? "Search results" : folder?.name || tab;
  function message(status) {
    return (
      {
        401: "Sign in again or check your credentials.",
        403: "This request is not allowed.",
        404: "Item unavailable or access has expired.",
        409: "Conflict. Check the name, folder contents or latest revision. Your draft is unchanged.",
        413: "The file exceeds the 16 MiB limit.",
        400: "Check the input and try again.",
      }[status] || "Service unavailable. Try again."
    );
  }
  async function api(path, method = "GET", body) {
    const headers = { "X-Elembra": "1" };
    if (body?.constructor === Object) {
      headers["Content-Type"] = "application/json";
      body = JSON.stringify(body);
    }
    const res = await fetch("/api/" + path, { method, headers, body });
    if (!res.ok) throw new Error(message(res.status));
    return res.headers.get("content-type")?.includes("json") ? res.json() : res;
  }
  async function run(fn) {
    if (busy) return;
    busy = true;
    err = "";
    try {
      await fn();
    } catch (e) {
      err = e.message;
    } finally {
      busy = false;
    }
  }
  async function refresh(q = query) {
    const result = await api("items?q=" + encodeURIComponent(q));
    me = result;
    items = result.items;
    query = q;
  }
  onMount(async () => {
    sso = await api("config")
      .then((c) => c.oidc)
      .catch(() => false);
    tenant = localStorage.getItem("elembra.tenant") || "";
    if (/^#(locked|share)=/.test(location.hash)) {
      const locked = location.hash.startsWith("#locked=");
      const [t, token] = location.hash.split("=")[1].split(".");
      shared = { tenant: t, token, locked };
      history.replaceState(null, "", "/");
    } else {
      try {
        await refresh();
      } catch (e) {
        if (!e.message.startsWith("Sign in")) err = e.message;
      }
    }
    ready = true;
  });
  async function signIn() {
    try {
      await api("login", "POST", { tenant, username, password, code });
      localStorage.setItem("elembra.tenant", tenant);
      await refresh();
    } finally {
      password = "";
      code = "";
    }
  }
  function download(blob, name) {
    const url = URL.createObjectURL(blob),
      a = document.createElement("a");
    a.href = url;
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 2000);
  }
  function leave() {
    if (draft === original || confirm("Discard unsaved edits?")) {
      clearTimeout(recoveryTimer);
      if (selected?.kind === "note" && !clearDraft(localStorage, draftKey(tenant, username, selected.id)))
        recoveryMessage = "The saved draft could not be removed from browser storage.";
      else recoveryMessage = "";
      return true;
    }
    return false;
  }
  function reset() {
    draft = original = "";
    selected = null;
  }
  function persistDraft() {
    if (selected?.kind !== "note" || !selected.owned) return;
    const key = draftKey(tenant, username, selected.id);
    if (!writeDraft(localStorage, key, selected.revision, original, draft))
      recoveryMessage = "Browser storage is unavailable; this draft cannot be recovered after closing the page.";
  }
  $: if (selected?.kind === "note" && selected.owned) {
    draft;
    original;
    clearTimeout(recoveryTimer);
    if (!(draft === original && staleRecovery))
      recoveryTimer = setTimeout(persistDraft, 400);
  }
  async function navigate(section, dir = null, q = "") {
    if (!leave()) return;
    await refresh(q);
    tab = section;
    folder = dir;
    reset();
  }
  async function openItem(i) {
    if (i.kind === "folder") return navigate("Files", i);
    const res = await api("items/" + i.id);
    if (i.kind === "file") download(await res.blob(), i.name);
    else {
      const content = await res.text();
      const key = draftKey(tenant, username, i.id);
      selected = i;
      original = content;
      draft = readDraft(localStorage, key, i.revision, content) ?? content;
      staleRecovery = false;
      recoveryMessage = draft === content ? "" : "Recovered your unsaved draft from this browser.";
      try {
        if (draft === content && localStorage.getItem(key)) {
          staleRecovery = true;
          recoveryMessage = "A saved draft is based on an older document revision and was kept in this browser. Open the latest revision before copying changes.";
        }
      } catch {
        recoveryMessage = "Browser storage is unavailable; draft recovery is disabled.";
      }
    }
  }
  async function create(kind, name, body) {
    const params = new URLSearchParams({ kind, name });
    if (folder) params.set("parent", folder.id);
    const i = await api("items?" + params, "POST", body);
    await refresh("");
    tab = "Files";
    if (modal.open) {
      modal.close();
      await new Promise((r) =>
        modal.addEventListener("close", r, { once: true }),
      );
    }
    if (kind === "note") await openItem({ ...i, owned: true });
  }
  async function save() {
    const snapshot = draft;
    const updated = await api(
      "items/" + selected.id + "?revision=" + selected.revision,
      "PUT",
      snapshot,
    );
    selected = { ...updated, owned: true };
    original = snapshot;
    staleRecovery = false;
    if (!writeDraft(localStorage, draftKey(tenant, username, selected.id), selected.revision, snapshot, draft))
      recoveryMessage = "Browser storage is unavailable; this draft cannot be recovered after closing the page.";
    else recoveryMessage = "";
    await refresh();
  }
  async function promptFor(type, i = null) {
    err = "";
    template = "Blank";
    action = type;
    shareType = "recipient";
    remove = false;
    selected = i;
    link = "";
    person = "";
    secret = "";
    value = type === "Rename" ? i.name : "";
    if (type === "History") {
      try {
        versions = await api("items/" + i.id + "/history");
      } catch (e) {
        selected = null;
        action = "";
        throw e;
      }
    }
    await tick();
    modal.showModal();
  }
  async function change(i, operation, extra = {}) {
    await api("items/" + i.id, "PATCH", { action: operation, ...extra });
    await refresh();
    modal.close();
  }
  async function submit() {
    if (action === "New note")
      return create(
        "note",
        value.endsWith(".md") ? value : value + ".md",
        templates[template],
      );
    if (action === "New folder") return create("folder", value, "");
    if (action === "Rename") return change(selected, "rename", { name: value });
    if (action === "Move")
      return change(selected, "move", { parent: value || null });
    if (action === "Share") return grant(false);
    if (action === "Groups") {
      await api("groups", "POST", { group: value, username: person, remove });
      modal.close();
      await refresh();
      return;
    }
    if (action === "Add member") {
      await api("members", "POST", { username: person, password: secret });
      secret = "";
      modal.close();
    }
  }
  async function grant(isPublic) {
    const result = await api(
      "items/" + selected.id + "/shares",
      "POST",
      isPublic
        ? { public: true, password: secret || undefined }
        : { public: false, [shareType]: value },
    );
    if (isPublic) {
      link = result.link;
      secret = "";
    } else modal.close();
    await refresh();
  }
  async function restore(revision) {
    const response = await api(
      "items/" + selected.id + "?revision=" + revision,
    );
    await api(
      "items/" + selected.id + "?revision=" + selected.revision,
      "PUT",
      await response.blob(),
    );
    modal.close();
    await refresh();
  }
  function size(n) {
    return n < 1024
      ? n + " B"
      : n < 1048576
        ? (n / 1024).toFixed(1) + " KB"
        : (n / 1048576).toFixed(1) + " MB";
  }
  function handleUnload(e) {
    if (original !== draft) {
      persistDraft();
      e.preventDefault();
      e.returnValue = true;
    }
  }
</script>

<svelte:head><title>Elembra · Workspace</title></svelte:head>
<svelte:window on:beforeunload={handleUnload} />
{#if ready && shared}
  <main class="signin">
    <form on:submit|preventDefault={() => run(getShared)}>
      <div class="brand"><img src="/mark.svg" alt="" />Elembra</div>
      <h1>Shared document</h1>
      {#if shared.locked}<label>
          Link password<input
            type="password"
            required
            bind:value={linkPassword}
            autocomplete="off"
          />
        </label>{/if}
      <button class="primary" disabled={busy}><Download />Download</button>
      {#if err}<p role="alert">
          Check the link and password. The link may be expired or temporarily
          locked.
        </p>{/if}
      <a href="/">Go to workspace</a>
    </form>
  </main>
{:else if ready && !me}
  <main class="signin">
    <form on:submit|preventDefault={() => run(signIn)}>
      <div class="brand"><img src="/mark.svg" alt="" />Elembra</div>
      <h1>Sign in</h1>
      <label>
        Workspace ID<input
          bind:value={tenant}
          required
          autocomplete="organization"
          placeholder="Tenant UUID"
        />
      </label>
      <label>
        Username<input bind:value={username} required autocomplete="username" />
      </label>
      <label>
        Password<input
          type="password"
          bind:value={password}
          required
          autocomplete="current-password"
        />
      </label>
      <label>
        Authenticator or recovery code<input
          bind:value={code}
          autocomplete="one-time-code"
          placeholder="If enabled"
        />
      </label>
      {#if err}<p role="alert">{err}</p>{/if}
      <button class="primary" disabled={busy}>Sign in <ChevronRight /></button>
      {#if sso}<button
          type="button"
          disabled={!tenant || busy}
          on:click={() =>
            run(async () => {
              location.assign(
                (await api("oidc/" + encodeURIComponent(tenant), "POST")).url,
              );
            })}
        >
          Single sign-on
        </button>{/if}
    </form>
  </main>
{:else if me}
  <div class="shell">
    <aside>
      <div class="brand"><img src="/mark.svg" alt="" />Elembra</div>
      <nav>
        {#each sections as [name, icon]}<button
            class:active={tab === name}
            on:click={() => run(() => navigate(name))}
          >
            <svelte:component this={icon} />{name}
          </button>{/each}
      </nav>
      <div class="account">
        {#if me.manager && !selected}<button
            on:click={() => run(() => promptFor("Add member", selected))}
          >
            <UserPlus />Add member
          </button><button on:click={() => run(() => promptFor("Groups"))}>
            <Users />Groups
          </button>{/if}
        <button
          on:click={() =>
            run(async () => {
              if (leave()) {
                await api("logout", "POST");
                reset();
                location.replace("/");
              }
            })}
        >
          <LogOut />Sign out
        </button>
      </div>
    </aside>
    <main class="workspace">
      {#if err}<p role="alert">{err}</p>{/if}
      {#if selected?.kind === "note" && !action}
        <div class="bar">
          <button
            on:click={() => {
              if (leave()) reset();
            }}
          >
            <ArrowLeft />Back
          </button>
          <small>
            Revision {selected.revision} · {selected.owned
              ? draft === original
                ? "Saved"
                : "Unsaved"
              : "Read only"}
          </small>
          {#if selected.owned}<button
              class="primary"
              disabled={busy || draft === original}
              on:click={() => run(save)}
            >
              Save
            </button>{/if}
        </div>
        {#if recoveryMessage}<p role="status">{recoveryMessage}</p>{/if}
        <h1>{selected.name}</h1>
        <textarea
          aria-label="Markdown"
          placeholder="Write in Markdown…"
          readonly={!selected.owned}
          bind:value={draft}></textarea>
      {:else}
        <form
          class="search"
          on:submit|preventDefault={(e) =>
            run(() =>
              navigate(tab, folder, e.target.elements.term.value.trim()),
            )}
        >
          <Search /><input
            name="term"
            placeholder="Search files and notes"
            aria-label="Search files and notes"
            value={query}
          />
          {#if query}<button
              type="button"
              aria-label="Clear"
              on:click={() => run(() => navigate(tab, folder))}
            >
              <X />
            </button>{/if}
        </form>
        <div class="bar">
          <h1>{title}</h1>
          {#if tab === "Files" || tab === "Notes"}
            <div class="tools">
              <input
                hidden
                type="file"
                bind:this={upload}
                on:change={() =>
                  run(async () => {
                    const f = upload.files[0];
                    upload.value = "";
                    if (f) await create("file", f.name, f);
                  })}
              />
              <button on:click={() => upload.click()}><Upload />Upload</button>
              <button on:click={() => run(() => promptFor("New folder"))}>
                <FolderPlus />New folder
              </button>
              <button
                class="primary"
                on:click={() => run(() => promptFor("New note"))}
              >
                <Plus />New note
              </button>
            </div>
          {/if}
        </div>
        {#if folder}<button
            on:click={() =>
              run(() =>
                navigate(
                  "Files",
                  items.find((i) => i.id === folder.parent),
                ),
              )}
          >
            <ArrowLeft />Up one level
          </button>{/if}
        <div class="row heading">
          <span>Name</span><span>Size</span><span>Actions</span>
        </div>
        {#each shown as i (i.id)}
          <div class="row">
            <button
              class="filename"
              disabled={i.trashed}
              on:click={() => run(() => openItem(i))}
            >
              {#if i.kind === "folder"}<Folder
                  color="#b65324"
                />{:else if i.kind === "note"}<FileText />{:else}<File />{/if}
              <span>{i.name}</span>{#if i.shared}<Users />{/if}
            </button>
            <small>{i.kind === "folder" ? "—" : size(i.size)}</small>
            <div class="tools">
              {#if i.trashed}<button
                  title="Restore"
                  on:click={() => run(() => change(i, "restore"))}
                >
                  <RotateCcw />Restore
                </button>
              {:else}
                {#if i.kind !== "folder"}<button
                    title="Download"
                    on:click={() =>
                      run(async () =>
                        download(
                          await (await api("items/" + i.id)).blob(),
                          i.name,
                        ),
                      )}
                  >
                    <Download />
                  </button>{/if}
                {#if i.owned}
                  {#if i.kind !== "folder"}
                    <button
                      title="Share"
                      on:click={() => run(() => promptFor("Share", i))}
                    >
                      <Share2 />
                    </button>
                    <button
                      title="History"
                      on:click={() => run(() => promptFor("History", i))}
                    >
                      <History />
                    </button>
                    <button
                      title="Move"
                      on:click={() => run(() => promptFor("Move", i))}
                    >
                      <FolderInput />
                    </button>
                  {/if}
                  <button
                    title="Rename"
                    on:click={() => run(() => promptFor("Rename", i))}
                  >
                    <Pencil />
                  </button>
                  <button
                    title="Move to trash"
                    on:click={() => run(() => change(i, "trash"))}
                  >
                    <Trash2 />
                  </button>
                {/if}{/if}
            </div>
          </div>
        {:else}<div class="empty">
            <Folder size={36} />
            <h2>{query ? "No matches" : "No items here yet"}</h2>
            {#if !query && tab === "Files"}Upload a file or create a Markdown
              note.{/if}
          </div>
        {/each}
      {/if}
    </main>
  </div>
  <dialog
    bind:this={modal}
    on:close={() => {
      action = "";
      selected = null;
      secret = "";
      link = "";
    }}
  >
    <form on:submit|preventDefault={() => run(submit)}>
      <div class="bar">
        <h2>{action}</h2>
        <button aria-label="Close" type="button" on:click={() => modal.close()}>
          <X />
        </button>
      </div>
      {#if selected}<small>{selected.name}</small>{/if}
      {#if action === "History"}
        {#each versions as [rev, bytes, date]}<div class="bar">
            <span>
              v{rev} · {size(bytes)}<br /><small>{date.slice(0, 16)} UTC</small>
            </span><button
              type="button"
              disabled={rev === selected.revision}
              on:click={() => run(() => restore(rev))}
            >
              Restore
            </button>
          </div>{/each}
      {:else}
        {#if action === "New note"}<label>
            Template<select bind:value={template}>
              {#each Object.keys(templates) as name}<option>
                  {name}
                </option>{/each}
            </select>
          </label>{/if}
        {#if action === "Move"}<label>
            Destination<select bind:value>
              <option value="">
                Files
              </option>{#each items.filter((i) => i.kind === "folder" && !i.trashed) as dir}<option
                  value={dir.id}
                >
                  {dir.name}
                </option>{/each}
            </select>
          </label>
        {:else if action === "Groups"}
          <label>
            Membership<select bind:value={remove}>
              <option value={false}>Add to group</option><option value={true}>
                Remove from group
              </option>
            </select>
          </label>
          <label>Group name<input bind:value required maxlength="63" /></label>
          <label>Username<input required bind:value={person} /></label>
          <small>
            Adding the first member creates the group. Members can read all
            active group shares.
          </small>
        {:else if action === "Add member"}<label>
            Username<input required bind:value={person} />
          </label><label>
            Initial password<input
              required
              minlength="15"
              type="password"
              bind:value={secret}
            />
          </label>
        {:else}
          {#if action === "Share"}<label>
              Share with<select bind:value={shareType}>
                <option value="recipient">Workspace member</option><option
                  value="group"
                >
                  Group
                </option>
              </select>
            </label>{/if}<label>
            {action === "Share"
              ? shareType === "group"
                ? "Group name"
                : "Username"
              : "Name"}<input bind:value required />
          </label>{/if}
        <button class="primary" disabled={busy}>
          {action === "Groups"
            ? "Update membership"
            : action === "Share"
              ? "Share read-only · 7 days"
              : action}
        </button>
        {#if action === "Share"}
          <label>
            Optional link password<input
              type="password"
              autocomplete="new-password"
              placeholder="15 or more characters"
              bind:value={secret}
            />
          </label>
          <button
            type="button"
            disabled={busy || (secret.length > 0 && secret.length < 15)}
            on:click={() => run(() => grant(true))}
          >
            Create public link · 7 days
          </button>
          {#if link}<input
              aria-label="Public link"
              readonly
              value={link}
              on:click={(e) => e.target.select()}
            />{/if}
          <button
            type="button"
            on:click={() =>
              run(async () => {
                await api("items/" + selected.id + "/shares", "DELETE");
                modal.close();
                await refresh();
              })}
          >
            Revoke all shares
          </button>
        {/if}
      {/if}
      {#if err}<p role="alert">{err}</p>{/if}
    </form>
  </dialog>
{/if}
