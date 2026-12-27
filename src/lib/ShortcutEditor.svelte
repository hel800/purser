<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { settings } from "./settings.svelte";
  import { comboFromEvent } from "./shortcuts";

  // The two global shortcuts with their ✎ to record a new combo, shared by
  // the keyboard-shortcut sheet and Settings. While recording, every key is
  // taken (and its default prevented), so the window's own keys (Esc to
  // close) must wait until `recording` is null again.

  type Id = "quick_add" | "list";

  let { recording = $bindable(null) }: { recording?: Id | null } = $props();
  let error = $state<string | null>(null);

  const rows: { id: Id; label: string; pretty: () => string }[] = [
    { id: "quick_add", label: "Quick-add popup", pretty: () => settings.quickAddPretty },
    { id: "list", label: "Todo list popup", pretty: () => settings.listPretty },
  ];

  onMount(() => {
    const unlisteners: UnlistenFn[] = [];
    void listen<string>("purser://shortcut-error", (e) => {
      error = e.payload;
    }).then((fn) => unlisteners.push(fn));
    // recording must never survive losing focus — a keystroke meant for
    // another application could otherwise reassign the shortcut. The window
    // stays open (backend keeps it while capturing); explain what happened:
    // a combo owned by another app triggers that app and steals focus.
    void getCurrentWindow()
      .onFocusChanged(({ payload: focused }) => {
        if (!focused && recording) {
          recording = null;
          void invoke("end_capture");
          error =
            "Recording stopped — that combination seems to be in use by " +
            "another application (it just triggered there). Try a different one.";
        }
      })
      .then((fn) => unlisteners.push(fn));
    return () => unlisteners.forEach((fn) => fn());
  });

  function startRecord(id: Id) {
    error = null;
    recording = id;
    // release our own hotkeys so the combo lands in this webview
    void invoke("begin_capture");
  }

  /** Stops a recording without assigning anything (also when the window closes). */
  export function cancelRecording() {
    if (!recording) return;
    recording = null;
    error = null;
    void invoke("end_capture");
  }

  async function onKeydown(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    if (e.repeat) return;
    if (e.key === "Escape") {
      cancelRecording();
      return;
    }
    const { combo, reason } = comboFromEvent(e);
    if (reason) {
      error = reason; // keep recording so another combo can be tried
      return;
    }
    if (!combo) return; // modifier only — the main key is still to come
    const id = recording;
    try {
      // set_shortcut re-registers both hotkeys itself on success
      await invoke("set_shortcut", { id, shortcut: combo });
      recording = null;
      error = null;
    } catch (err) {
      error = String(err); // keep recording so another combo can be tried
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#each rows as row (row.id)}
  <div class="row">
    <span class="keys">
      {#if recording === row.id}
        <span class="rec-hint">Press a shortcut…</span>
      {:else}
        <kbd>{row.pretty()}</kbd>
      {/if}
      <button
        class="pen"
        class:cancel={recording === row.id}
        title={recording === row.id ? "Cancel recording (Esc)" : "Change shortcut"}
        onclick={() => (recording === row.id ? cancelRecording() : startRecord(row.id))}
      >
        {recording === row.id ? "✕" : "✎"}
      </button>
    </span>
    <span class="label">{row.label}</span>
  </div>
{/each}
{#if error}<p class="error">{error}</p>{/if}

<style>
  .row {
    display: flex;
    align-items: center;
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
  /* pencil next to the shortcut, as in the todo list; while recording the
     same slot holds the ✕ cancel, so the row never shifts */
  .pen {
    background: none;
    border: none;
    padding: 0;
    width: 16px;
    font-size: 12px;
    color: var(--text-dim);
    cursor: pointer;
    flex-shrink: 0;
    opacity: 0.45;
  }
  .row:hover .pen,
  .pen.cancel {
    opacity: 1;
  }
  .pen:hover {
    color: var(--accent);
    opacity: 1;
  }
  .pen.cancel:hover {
    color: var(--danger);
  }
  .rec-hint {
    /* same box metrics as a kbd (invisible borders included), so swapping
       between them never changes the row height */
    display: inline-block;
    padding: 1px 5px;
    border: 1px solid transparent;
    border-bottom-width: 2px;
    font-size: 11px;
    color: var(--accent);
    white-space: nowrap;
  }
  .error {
    margin-top: 6px;
    font-size: 11px;
    color: var(--danger);
  }
</style>
