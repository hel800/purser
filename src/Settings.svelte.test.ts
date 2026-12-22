import { beforeEach, describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { emit, listen } from "@tauri-apps/api/event";
import type { DatabaseSync } from "node:sqlite";
import { argsOf, installIpc, type IpcCall, type IpcHandler } from "./test/ipc";
import { createDatabase, sqlHandlers } from "./test/sqlite";
import { freezeAt } from "./test/clock";
import { TEST_SETTINGS } from "./test/settings";
import { settings, type AppSettings } from "./lib/settings.svelte";
import Settings from "./Settings.svelte";

let calls: IpcCall[];
let db: DatabaseSync;
let autostart: { enabled: boolean; editable: boolean };

const jira = { id: "jira", category: "work", refreshMinutes: 15 };

async function renderSettings(handlers: Record<string, IpcHandler> = {}, stored: AppSettings = TEST_SETTINGS) {
  calls = installIpc(
    {
      ...sqlHandlers(db),
      get_settings: () => stored,
      get_autostart: () => autostart,
      set_autostart: ({ enabled }) => (autostart = { ...autostart, enabled: enabled as boolean }),
      list_sources: () => [],
      ...handlers,
    },
    "settings"
  );
  render(Settings);
  await screen.findByText(stored.quickAddPretty);
}

const checkbox = (label: string) => screen.getByLabelText(label, { exact: false }) as HTMLInputElement;

beforeEach(() => {
  freezeAt(new Date(2026, 9, 16, 9, 30));
  db = createDatabase();
  autostart = { enabled: true, editable: true };
  settings.dateLanguage = "en";
  settings.hour24 = true;
});

describe("Settings", () => {
  it("shows the current settings", async () => {
    await renderSettings({}, { ...TEST_SETTINGS, hour24: false, autoUpdateCheck: false, dateLanguage: "de" });
    await waitFor(() => expect(checkbox("Start with Windows").checked).toBe(true));
    expect(checkbox("24-hour clock").checked).toBe(false);
    expect(checkbox("Check for updates automatically").checked).toBe(false);
    expect(checkbox("Deutsch").checked).toBe(true);
    expect(checkbox("English").checked).toBe(false);
    expect(screen.getByText("Ctrl+Alt+L")).toBeTruthy();
    // the example follows the clock and the date language
    expect(screen.getByText("Fr., 16. Okt. 5:00 p.m.")).toBeTruthy();
  });

  it("changes the settings in the backend", async () => {
    await renderSettings();
    await fireEvent.click(checkbox("24-hour clock"));
    await fireEvent.click(checkbox("Check for updates automatically"));
    await fireEvent.click(checkbox("Deutsch"));
    expect(argsOf(calls, "change_settings")).toEqual([
      { change: { hour24: false } },
      { change: { autoUpdateCheck: false } },
      { change: { dateLanguage: "de" } },
    ]);
  });

  it("shows a refused change and puts the box back", async () => {
    await renderSettings({
      change_settings: () => {
        throw "settings.json is read-only";
      },
    });
    await fireEvent.click(checkbox("24-hour clock"));
    expect(await screen.findByText("settings.json is read-only")).toBeTruthy();
    expect(checkbox("24-hour clock").checked).toBe(true);
    await fireEvent.click(checkbox("Deutsch"));
    await waitFor(() => expect(checkbox("English").checked).toBe(true));
    expect(checkbox("Deutsch").checked).toBe(false);
    // gone the next time the window is shown
    await emit("purser://dialog-shown");
    await waitFor(() => expect(screen.queryByText("settings.json is read-only")).toBeNull());
  });

  it("takes today again when shown, for the example", async () => {
    await renderSettings();
    expect(screen.getByText("Fri 16 Oct 17:00")).toBeTruthy();
    freezeAt(new Date(2026, 9, 17, 8, 0));
    await emit("purser://dialog-shown");
    expect(await screen.findByText("Sat 17 Oct 17:00")).toBeTruthy();
  });

  it("follows settings changed elsewhere", async () => {
    await renderSettings();
    expect(screen.getByText("Fri 16 Oct 17:00")).toBeTruthy();
    await emit("purser://settings-changed", { ...TEST_SETTINGS, dateLanguage: "de" });
    expect(await screen.findByText("Fr., 16. Okt. 17:00")).toBeTruthy();
    expect(checkbox("Deutsch").checked).toBe(true);
  });

  it("switches Start with Windows and shows the state the backend reports", async () => {
    await renderSettings({
      // switching failed: still on
      set_autostart: () => autostart,
    });
    await waitFor(() => expect(checkbox("Start with Windows").checked).toBe(true));
    await fireEvent.click(checkbox("Start with Windows"));
    expect(argsOf(calls, "set_autostart")).toEqual([{ enabled: false }]);
    await waitFor(() => expect(checkbox("Start with Windows").checked).toBe(true));
  });

  it("disables Start with Windows in dev builds", async () => {
    autostart = { enabled: false, editable: false };
    await renderSettings();
    expect(await screen.findByText("release builds only")).toBeTruthy();
    expect(checkbox("Start with Windows").disabled).toBe(true);
  });

  it("reads Start with Windows and the sources again each time it is shown", async () => {
    await renderSettings();
    await waitFor(() => expect(argsOf(calls, "get_autostart")).toHaveLength(1));
    await emit("purser://dialog-shown");
    await waitFor(() => expect(argsOf(calls, "get_autostart")).toHaveLength(2));
    expect(argsOf(calls, "list_sources")).toHaveLength(2);
  });

  it("closes with Esc and the ✕, stopping a recording first", async () => {
    await renderSettings();
    await fireEvent.keyDown(window, { key: "Escape" });
    await fireEvent.click(screen.getByTitle("Close (Esc)"));
    expect(argsOf(calls, "close_settings")).toHaveLength(2);
    expect(argsOf(calls, "end_capture")).toHaveLength(0);

    await fireEvent.click(screen.getAllByTitle("Change shortcut")[0]!);
    // Esc ends the recording, not the window
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(argsOf(calls, "end_capture")).toHaveLength(1);
    expect(argsOf(calls, "close_settings")).toHaveLength(2);

    await fireEvent.click(screen.getAllByTitle("Change shortcut")[1]!);
    await fireEvent.click(screen.getByTitle("Close (Esc)"));
    expect(argsOf(calls, "end_capture")).toHaveLength(2);
    expect(argsOf(calls, "close_settings")).toHaveLength(3);
  });

  it("records a global shortcut", async () => {
    await renderSettings();
    await fireEvent.click(screen.getAllByTitle("Change shortcut")[1]!);
    expect(argsOf(calls, "begin_capture")).toHaveLength(1);
    await fireEvent.keyDown(window, { key: "M", code: "KeyM", keyCode: 77, ctrlKey: true, altKey: true });
    expect(argsOf(calls, "set_shortcut")).toEqual([{ id: "list", shortcut: "ctrl+alt+m" }]);
  });

  it("keeps Tab inside the window", async () => {
    await renderSettings();
    const focusables = [...document.querySelectorAll<HTMLElement>("button:not([disabled]), input:not([disabled])")];
    focusables[focusables.length - 1]!.focus();
    await fireEvent.keyDown(window, { key: "Tab" });
    expect(document.activeElement).toBe(focusables[0]);
    await fireEvent.keyDown(window, { key: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(focusables[focusables.length - 1]);
  });
});

describe("Settings: data sources", () => {
  it("says when none are configured", async () => {
    await renderSettings();
    expect(await screen.findByText(/None configured/)).toBeTruthy();
    expect((screen.getByText("Refresh now") as HTMLButtonElement).disabled).toBe(true);
  });

  it("lists the sources with their last sync", async () => {
    db.prepare("INSERT INTO source_syncs (source_id, synced_at) VALUES (?, ?)").run(
      "jira",
      new Date(2026, 9, 16, 9, 4).toISOString()
    );
    await renderSettings({
      list_sources: () => [jira, { id: "github", category: "github", refreshMinutes: 60 }],
    });
    expect(await screen.findByText("synced 09:04")).toBeTruthy();
    expect(screen.getByText("#work · every 15 min")).toBeTruthy();
    expect(screen.getByText("not synced yet")).toBeTruthy();
  });

  it("updates the sync time after a refresh", async () => {
    await renderSettings({ list_sources: () => [jira] });
    expect(await screen.findByText("not synced yet")).toBeTruthy();
    db.prepare("INSERT INTO source_syncs (source_id, synced_at) VALUES (?, ?)").run(
      "jira",
      new Date(2026, 9, 16, 9, 30).toISOString()
    );
    await emit("purser://todos-changed");
    expect(await screen.findByText("synced 09:30")).toBeTruthy();
  });

  it("shows a broken sources.json", async () => {
    await renderSettings({
      list_sources: () => {
        throw "sources.json is invalid: expected value at line 1";
      },
    });
    expect(await screen.findByText(/sources.json is invalid/)).toBeTruthy();
  });

  it("asks the popup to refresh, shows the file and opens the guide", async () => {
    await renderSettings({ list_sources: () => [jira] });
    await screen.findByText("jira");

    let refreshRequests = 0;
    await listen("purser://refresh-sources", () => refreshRequests++);
    await fireEvent.click(screen.getByText("Refresh now"));
    await waitFor(() => expect(refreshRequests).toBe(1));
    await fireEvent.click(screen.getByText("Show sources.json"));
    expect(argsOf(calls, "reveal_sources_file")).toHaveLength(1);
    await fireEvent.click(screen.getByText("How to set up"));
    expect(argsOf(calls, "plugin:opener|open_url")).toEqual([
      expect.objectContaining({ url: expect.stringContaining("docs/data-sources.md") }),
    ]);
  });
});
