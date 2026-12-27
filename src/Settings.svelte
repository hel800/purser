<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Logo from "./lib/Logo.svelte";
  import ShortcutEditor from "./lib/ShortcutEditor.svelte";
  import { initSettings, settings, type AppSettings } from "./lib/settings.svelte";
  import { formatDue } from "./lib/parse";
  import { keepTabInside } from "./lib/focus";
  import { sourceSyncTimes } from "./lib/db";
  import { formatSyncTime, type Source } from "./lib/sources";

  const SOURCES_DOCS_URL = "https://github.com/hel800/purser/blob/main/docs/data-sources.md";

  const DATE_LANGUAGES: { value: AppSettings["dateLanguage"]; label: string }[] = [
    { value: "auto", label: "Automatic (Windows language)" },
    { value: "en", label: "English" },
    { value: "de", label: "Deutsch" },
  ];

  interface Autostart {
    enabled: boolean;
    /** false in dev builds, which must not start with Windows */
    editable: boolean;
  }

  let autostart = $state<Autostart>({ enabled: false, editable: true });
  let sources = $state<Source[]>([]);
  let sourcesError = $state<string | null>(null);
  let syncTimes = $state<Record<string, string>>({});
  let recording = $state<"quick_add" | "list" | null>(null);
  let editor = $state<ShortcutEditor>();
  let changeError = $state<string | null>(null);
  /** Taken again each time the window is shown, so the example stays today. */
  let today = $state(new Date());

  /** Today at 17:00, as a due date shows it with the current settings (it
   *  follows them: formatDue reads the clock and language setting). */
  const example = $derived.by(() => {
    const at = new Date(today.getFullYear(), today.getMonth(), today.getDate(), 17);
    return formatDue(at.toISOString());
  });

  onMount(() => {
    const unlisteners: UnlistenFn[] = [];
    void initSettings();
    void reload();
    // hidden, never destroyed: what may have changed meanwhile is read again
    // each time the window comes up (Start with Windows, sources.json)
    void listen("purser://dialog-shown", reload).then((fn) => unlisteners.push(fn));
    // a source sync writes the todos
    void listen("purser://todos-changed", loadSyncTimes).then((fn) => unlisteners.push(fn));
    return () => unlisteners.forEach((fn) => fn());
  });

  async function reload() {
    today = new Date();
    changeError = null;
    try {
      autostart = await invoke<Autostart>("get_autostart");
    } catch {
      // keep the last known state
    }
    try {
      sources = await invoke<Source[]>("list_sources");
      sourcesError = null;
    } catch (e) {
      sources = [];
      sourcesError = String(e);
    }
    await loadSyncTimes();
  }

  async function loadSyncTimes() {
    try {
      syncTimes = await sourceSyncTimes();
    } catch {
      // no database yet: nothing synced
    }
  }

  async function setAutostart(input: HTMLInputElement) {
    // the backend answers with the actual state, also when switching failed;
    // the box is set from it directly, since an unchanged state would not
    // re-render the already flipped box
    autostart = await invoke<Autostart>("set_autostart", { enabled: input.checked });
    input.checked = autostart.enabled;
  }

  type Changeable = Pick<AppSettings, "hour24" | "autoUpdateCheck" | "dateLanguage">;

  async function change(patch: Partial<Changeable>) {
    // the backend saves and sends purser://settings-changed to every window
    try {
      await invoke("change_settings", { change: patch });
      changeError = null;
    } catch (e) {
      changeError = String(e);
      showStoredSettings();
    }
  }

  /** Puts the boxes back to the stored settings after a refused change. Set
   *  directly: the unchanged state would not re-render the flipped control. */
  function showStoredSettings() {
    for (const input of document.querySelectorAll<HTMLInputElement>("input[data-setting]")) {
      const key = input.dataset.setting as keyof Changeable;
      input.checked = input.type === "radio" ? settings[key] === input.value : settings[key] === true;
    }
  }

  /** The popup runs the sources (it is always loaded); it refreshes them now. */
  function refreshSources() {
    void emit("purser://refresh-sources");
  }

  function close() {
    editor?.cancelRecording();
    void invoke("close_settings");
  }

  function onKeydown(e: KeyboardEvent) {
    // a recording takes every key, Esc included (see ShortcutEditor)
    if (recording || e.defaultPrevented) return;
    if (e.key === "Escape") {
      close();
    } else if (e.key === "Tab") {
      keepTabInside(e);
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<main data-tauri-drag-region>
  <header data-tauri-drag-region>
    <Logo size={18} />
    <span class="title">Settings</span>
    <button class="close" title="Close (Esc)" onclick={close}>✕</button>
  </header>

  <div class="sheet">
    <section>
      <h2>General</h2>
      <label class={["option", { off: !autostart.editable }]}>
        <input
          type="checkbox"
          checked={autostart.enabled}
          disabled={!autostart.editable}
          onchange={(e) => setAutostart(e.currentTarget)}
        />
        Start with Windows
        {#if !autostart.editable}<span class="aside">release builds only</span>{/if}
      </label>
      <label class="option">
        <input
          type="checkbox"
          data-setting="hour24"
          checked={settings.hour24}
          onchange={(e) => change({ hour24: e.currentTarget.checked })}
        />
        24-hour clock
      </label>
      <label class="option">
        <input
          type="checkbox"
          data-setting="autoUpdateCheck"
          checked={settings.autoUpdateCheck}
          onchange={(e) => change({ autoUpdateCheck: e.currentTarget.checked })}
        />
        Check for updates automatically
      </label>
    </section>

    <section>
      <h2>Date input</h2>
      {#each DATE_LANGUAGES as language (language.value)}
        <label class="option">
          <input
            type="radio"
            name="date-language"
            value={language.value}
            data-setting="dateLanguage"
            checked={settings.dateLanguage === language.value}
            onchange={() => change({ dateLanguage: language.value })}
          />
          {language.label}
        </label>
      {/each}
      <p class="note">Due dates are typed and shown in this language, e.g. <span class="example">{example}</span></p>
      {#if changeError}<p class="error">{changeError}</p>{/if}
    </section>

    <section>
      <h2>Global shortcuts</h2>
      <ShortcutEditor bind:this={editor} bind:recording />
    </section>

    <section>
      <h2>Data sources</h2>
      {#if sourcesError}
        <p class="error">{sourcesError}</p>
      {:else if sources.length === 0}
        <p class="note">None configured. Items from Jira or other systems show up as read-only todos.</p>
      {:else}
        {#each sources as source (source.id)}
          {const syncedAt = $derived(syncTimes[source.id])}
          <div class="source">
            <span class="source-id">{source.id}</span>
            <span class="aside">#{source.category} · every {source.refreshMinutes} min</span>
            <span class="synced">
              {syncedAt ? `synced ${formatSyncTime(syncedAt)}` : "not synced yet"}
            </span>
          </div>
        {/each}
      {/if}
      <div class="actions">
        <button class="small-btn" onclick={refreshSources} disabled={sources.length === 0} title="Refresh all data sources now (F5 in the popup)">
          Refresh now
        </button>
        <button class="small-btn" onclick={() => invoke("reveal_sources_file")} title="Show sources.json in Explorer">
          Show sources.json
        </button>
        <button class="link" onclick={() => openUrl(SOURCES_DOCS_URL)}>How to set up</button>
      </div>
    </section>
  </div>
</main>

<style>
  main {
    display: flex;
    flex-direction: column;
    height: 100vh;
    border: 1px solid var(--border);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
  }
  .title {
    font-size: 13px;
    font-weight: 600;
    letter-spacing: 0.03em;
  }
  .close {
    margin-left: auto;
    background: none;
    border: none;
    padding: 2px 4px;
    font-size: 13px;
    color: var(--text-dim);
    cursor: pointer;
  }
  .close:hover {
    color: var(--text);
  }
  .sheet {
    flex: 1;
    overflow-y: auto;
    padding: 8px 14px 14px;
  }
  section {
    margin-top: 14px;
  }
  section:first-child {
    margin-top: 4px;
  }
  h2 {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--accent);
    margin-bottom: 4px;
  }
  .option {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 0;
    font-size: 12px;
    cursor: pointer;
  }
  .option.off {
    color: var(--text-dim);
    cursor: default;
  }
  input {
    accent-color: var(--accent);
    margin: 0;
  }
  .aside {
    font-size: 11px;
    color: var(--text-dim);
  }
  .note {
    margin-top: 4px;
    font-size: 11px;
    color: var(--text-dim);
    line-height: 1.5;
  }
  .example {
    color: var(--ok);
    white-space: nowrap;
  }
  .error {
    font-size: 11px;
    color: var(--danger);
    word-break: break-word;
  }
  .source {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 3px 0;
    font-size: 12px;
  }
  .source-id {
    font-weight: 600;
  }
  .synced {
    margin-left: auto;
    font-size: 11px;
    color: var(--text-dim);
    white-space: nowrap;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
  }
  .small-btn:disabled {
    opacity: 0.45;
    cursor: default;
    color: var(--text-dim);
    border-color: var(--border);
  }
  .link {
    margin-left: auto;
    background: none;
    border: none;
    padding: 0;
    font: inherit;
    font-size: 12px;
    color: var(--accent);
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
</style>
