<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import Logo from "./lib/Logo.svelte";
  import ShortcutEditor from "./lib/ShortcutEditor.svelte";
  import { initSettings } from "./lib/settings.svelte";
  import { dateLanguage } from "./lib/parse";
  import { keepTabInside } from "./lib/focus";

  let recording = $state<"quick_add" | "list" | null>(null);
  let editor = $state<ShortcutEditor>();

  onMount(() => {
    void initSettings();
  });

  function close() {
    editor?.cancelRecording();
    void invoke("close_help");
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
    <span class="title">Keyboard shortcuts</span>
    <button class="close" title="Close (Esc)" onclick={close}>✕</button>
  </header>

  <div class="sheet">
    <section>
      <h2>Global</h2>
      <ShortcutEditor bind:this={editor} bind:recording />
    </section>

    <section>
      <h2>Todo list</h2>
      <div class="row"><span class="keys"><kbd>↑</kbd> <kbd>↓</kbd> or <kbd>J</kbd> <kbd>K</kbd></span><span class="label">Navigate</span></div>
      <div class="row"><span class="keys"><kbd>Enter</kbd></span><span class="label">Mark selected as done</span></div>
      <div class="row"><span class="keys"><kbd>Tab</kbd></span><span class="label">Switch between Open and Done</span></div>
      <div class="row"><span class="keys"><kbd>O</kbd></span><span class="label">Open link (source item, or first link in notes)</span></div>
      <div class="row"><span class="keys"><kbd>F5</kbd></span><span class="label">Refresh data sources</span></div>
      <div class="row"><span class="keys"><kbd>E</kbd> or <kbd>F2</kbd></span><span class="label">Edit text</span></div>
      <div class="row"><span class="keys"><kbd>D</kbd></span><span class="label">Edit due date (empty removes it)</span></div>
      <div class="row"><span class="keys"><kbd>C</kbd></span><span class="label">Change category</span></div>
      <div class="row"><span class="keys"><kbd>Space</kbd></span><span class="label">Show / hide notes</span></div>
      <div class="row"><span class="keys"><kbd>N</kbd></span><span class="label">Edit notes (Ctrl+Enter saves)</span></div>
      <div class="row"><span class="keys"><kbd>T</kbd></span><span class="label">Cycle category filter</span></div>
      <div class="row"><span class="keys"><kbd>F</kbd></span><span class="label">Cycle due-date filter</span></div>
      <div class="row"><span class="keys"><kbd>Del</kbd></span><span class="label">Delete permanently (Done view)</span></div>
      <div class="row"><span class="keys"><kbd>L</kbd></span><span class="label">Full-size view, view only (<kbd>Ctrl+P</kbd> prints)</span></div>
      <div class="row"><span class="keys"><kbd>Ctrl+,</kbd></span><span class="label">Settings</span></div>
      <div class="row"><span class="keys"><kbd>Esc</kbd></span><span class="label">Close popup</span></div>
    </section>

    <section>
      <h2>Quick-add</h2>
      <div class="row"><span class="keys"><kbd>Enter</kbd></span><span class="label">Save todo</span></div>
      <div class="row"><span class="keys"><kbd>Tab</kbd> or <kbd>→</kbd></span><span class="label">Accept category suggestion</span></div>
      <div class="row"><span class="keys"><kbd>//</kbd></span><span class="label">Everything after becomes a note</span></div>
      <div class="row"><span class="keys"><kbd>Ctrl+⌫</kbd></span><span class="label">Clear input</span></div>
      <div class="row"><span class="keys"><kbd>Esc</kbd></span><span class="label">Hide popup</span></div>
    </section>

    <section>
      <h2>Dates</h2>
      {#if dateLanguage() === "de"}
        <div class="row"><span class="keys"><kbd>Fr 15 Uhr</kbd></span><span class="label">Weekday and time</span></div>
        <div class="row"><span class="keys"><kbd>morgen</kbd> <kbd>in 2 Wochen</kbd></span><span class="label">Relative</span></div>
        <div class="row"><span class="keys"><kbd>Ende Oktober</kbd></span><span class="label">Also Anfang, Mitte</span></div>
        <div class="row"><span class="keys"><kbd>KW 44</kbd></span><span class="label">Monday of calendar week 44</span></div>
        <div class="row"><span class="keys"><kbd>23.12.</kbd></span><span class="label">23 December, the nearest one</span></div>
      {:else}
        <div class="row"><span class="keys"><kbd>friday 5pm</kbd></span><span class="label">Weekday and time</span></div>
        <div class="row"><span class="keys"><kbd>tomorrow</kbd> <kbd>in 2 weeks</kbd></span><span class="label">Relative</span></div>
        <div class="row"><span class="keys"><kbd>end of October</kbd></span><span class="label">Also early, mid</span></div>
      {/if}
      <div class="row"><span class="keys"><kbd>20261223</kbd></span><span class="label">Compact date</span></div>
      <p class="note">Language: Settings (<kbd>Ctrl+,</kbd>) → Date input</p>
    </section>

    <p class="tip">
      Dates and <kbd>#categories</kbd> parse as you type — try
      <span class="code">
        {dateLanguage() === "de" ? "pay rent Fr 17 Uhr #finance" : "pay rent friday 5pm #finance"}
      </span>
    </p>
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
    padding: 8px 14px 12px;
    display: flex;
    flex-direction: column;
  }
  section {
    margin-top: 10px;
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
  .row {
    display: flex;
    align-items: baseline;
    gap: 10px;
    padding: 3px 0;
    font-size: 12px;
    color: var(--text);
  }
  .label {
    flex: 1;
  }
  .keys {
    flex: 0 0 auto;
    min-width: 120px;
    font-size: 11px;
    white-space: nowrap;
  }
  .note {
    margin: 4px 0 0;
    font-size: 11px;
    color: var(--text-dim);
  }
  .tip {
    margin-top: auto;
    padding-top: 10px;
    border-top: 1px solid var(--border);
    font-size: 12px;
    color: var(--text-dim);
    line-height: 1.5;
  }
  .tip .code {
    display: block;
    margin-top: 4px;
    font-family: "Cascadia Mono", Consolas, monospace;
    color: var(--ok);
  }
</style>