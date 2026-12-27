<img src="src/assets/purser-wordmark.svg" alt="Purser" width="260">

A keyboard-driven todo app that lives in the system tray. Built with Tauri 2, Svelte 5 and SQLite.

## Install

Download the latest `Purser_x.y.z_x64-setup.exe` from the
[Releases](https://github.com/hel800/purser/releases) page and run it
(Windows 10/11 x64; WebView2 is bootstrapped automatically if missing).

Once installed, Purser checks for a newer release when it starts and once a
day after that. If there is one, the popup shows a banner — `U` installs it
(the installer runs and Purser restarts); `✕` postpones it until the next
check. Tray menu → **Check for updates…** looks right away.

## Usage

| Shortcut | Action |
| --- | --- |
| `Ctrl+Alt+N` | Quick-add popup (global, remappable) |
| `Ctrl+Alt+L` | Todo list popup above the tray/clock (global, remappable) |
| `Enter` | Quick-add: save · List: tick selected todo (moves it to Done) |
| `Tab` / `→` | Quick-add: accept the inline category suggestion |
| `Ctrl+⌫` | Quick-add: clear the input |
| `↑` / `↓` (or `j` / `k`) | Navigate the list |
| `E` or `F2` | Edit the text of the selected open todo |
| `D` | Edit due date of the selected open todo (natural language, empty removes it) |
| `C` | Change the category of the selected open todo (type to filter the list; `Enter` assigns the typed name, creating it if new; `Tab` / `→` completes) |
| `Space` | Show/hide the notes of the selected todo |
| `O` | Open the selected todo's link: a [data source](#external-data-sources) item in the browser, otherwise the first link in its notes |
| `N` | Edit the notes of the selected open todo (`Ctrl+Enter` saves, empty removes) |
| `T` | Cycle the category filter (all → each category → no category) |
| `F` | Cycle the due-date filter (all → today → this week → soon/overdue → overdue → no date) |
| `Tab` | Switch between Open and Done view |
| `F5` | Refresh all [data sources](#external-data-sources) |
| `Del` | Done view: delete permanently |
| `L` | Toggle between the small popup and the full-size view |
| `Ctrl+P` | Full-size view: print or save as PDF (the small popup points you there) |
| `U` | Install the offered update (when the update banner is showing) |
| `?` / `F1` | Open the keyboard-shortcuts sheet (also remaps the two global shortcuts) |
| `Ctrl+,` | Open Settings (popup, quick-add and full-size view) |
| `Esc` (or clicking elsewhere) | Dismiss popup |

Left-clicking the tray icon also opens the list; right-click shows a menu.
The same menu opens from a left or right click on the Purser logo in the
popup, quick-add and full-size view, without the entry for the window you're
in. Settings, the keyboard-shortcuts sheet and About, opened from a window,
stay on top of it; closing them with `Esc` or ✕ returns to that window.
The two global shortcuts can be reassigned in Settings or the
keyboard-shortcuts sheet (`?` or `F1`); the ✎ records the next combination
you press. The key is taken as your keyboard layout labels it: on a German
keyboard `Ctrl+Alt+Z` is the key marked Z, and keys like `ö`, `ä`, `ü` or `+`
work too (on Windows; elsewhere only punctuation that exists on a US
keyboard). The numpad and the `<` key next to the left Shift are not
supported.

### Settings

Tray menu → **Settings…**, `Ctrl+,` or the ⚙ button in the popup's footer.
Changes apply right away and are stored in `settings.json` next to the
database.

- **Start with Windows** — toggles autostart (release builds only; on by
  default after the first release-build launch, your choice sticks afterwards)
- **24-hour clock** — switches due-date display between 24 h and 12 h (`5:00 p.m.`)
- **Check for updates automatically** — on by default; looks for a newer
  release at startup, once a day and when the popup opens. Off means only
  the tray's **Check for updates…** looks
- **Date input** — the language due dates are typed and shown in:
  **Automatic** (default, German on a German Windows, English otherwise),
  **English** or **Deutsch**. Only one language is active at a time, and
  dates are shown in it too (`Fri 16 Oct` or `Fr., 16. Okt.`)
- **Global shortcuts** — the two global shortcuts, each with a ✎ to record
  a new combination
- **Data sources** — the configured [data sources](#external-data-sources)
  with their last sync; **Refresh now**, **Show sources.json** (in Explorer)
  and a link to the setup guide

### Quick-add syntax

One line, natural language — dates and categories are parsed as you type:

```
pay rent friday 5pm #finance
prepare demo tomorrow 9am #work // agenda: budget, https://example.com/prep
water plants
```

- Dates/times are parsed with [chrono-node](https://github.com/wanasit/chrono)
  in the **Date input** language (Settings):
  - English: `friday 5pm`, `tomorrow`, `in 2 weeks`, `Aug 20`,
    `coming monday`, `early/mid/end of October`, …
    Times need am/pm in any spelling: `5pm`, `5 PM`, `5:30 p.m.`, `5A.M.`
  - German: `Fr 15 Uhr`, `Freitag 1500`, `morgen`, `übermorgen`,
    `nächsten`/`kommenden Montag`, `in 2 Monaten`, `Anfang/Mitte/Ende Oktober`,
    `KW 44` (its Monday), `23.12.2026`, `23.12.` (the nearest 23 Dec), …
    Weekday abbreviations (`Mo` … `So`) count only when capitalised and not
    the first word of the line, so `so bald wie möglich` and
    `So schnell es geht` stay text; with a time (`Fr 15 Uhr Zahnarzt`) they
    always count
  - Both: compact dates like `20261223`
  - Numbers follow the language: `11.10.2026` is 11 October in German and
    10 November in English (US order)
  - A date without a time (`friday`, `23.12.`) is just that day: it shows no
    time and only becomes overdue once the day is over
  - A date without a year (`10 Oct`, `23.12.`, `KW 44`) is this year's, or
    next year's once this year's lies more than 30 days back. One that has
    just passed stays in the past and is flagged (see below) instead of
    jumping almost a year ahead
  - `last friday` / `letzten Freitag` is the previous Friday
- `#word` assigns a category (created on the fly); existing category names
  autocomplete inline — `Tab` or `→` accepts the grayed-out suggestion
- Everything after a `//` (preceded by a space) becomes the todo's note —
  dates and `#tags` in the note are left untouched, and URLs like
  `https://…` in the title are never mistaken for the separator
- A half-typed todo survives closing the popup and is still there when it reopens

### Importing todos

Tray menu → **Import todos…** (or the `⇧` button in the popup's footer)
picks a `.txt` or `.csv` file and adds its todos. Import only ever adds — existing todos and
categories are never changed. Examples live in [`samples/import`](samples/import).

- **`.txt`** — one todo per line in quick-add syntax
  (`title #category next monday //a note`); blank lines are ignored and a
  leading `•` bullet (pasted from Confluence, Word, …) is dropped. Markdown
  is not supported — `[ ]` or `[text](url)` stay plain text
- **Links become notes** — a URL in the title moves into the note, and a
  `#tag` at the very end of a note becomes the category when the title has
  none (`call Bob //https://… #work`). A line that is only a URL has no
  todo text and is skipped
- **`.csv`** (`,` `;` or tab separated, quoted fields supported):
  - with a header row: a `text` (or `todo`/`task`/`title`) column in
    quick-add syntax, plus optional `due`, `category` and `notes` columns
    that take precedence over what the text says. A row whose `due` cell
    can't be read as a date is skipped; a `category` cell that isn't a
    valid `#tag` name (e.g. contains spaces) is ignored
  - Jira exports, recognized by the English column names `Issue key` and
    `Summary`: the title is `KEY Summary` as-is, `Due Date` becomes the due
    date, a `Description` column (if exported) the note. Issues in status
    Done, Closed, Resolved, Cancelled, Rejected, Won't Do or Completed are
    skipped. An export with localized (e.g. German) column names is read as
    a plain CSV
  - without a header: each row is joined into one quick-add line
- Files may be UTF-8, UTF-16 with byte-order mark (Excel "Unicode text"), or
  Latin-1 (older Excel CSV exports) — umlauts come through in all three
- Exact copies of existing todos (same text, category, due date and note —
  open or done) are not imported again; the summary says how many. Relative
  dates with a time of day, like `in 2 weeks`, include the moment of import,
  so importing such a line again later adds a new todo
- More than 50 new todos need a confirmation; unreadable, empty, binary,
  malformed or larger than 200 KB files are rejected with an error and
  nothing is imported

### Categories and due dates

- The list groups todos by color-coded category, ordered by due date within
  each group; todos without a category come last
- Hover a category header and click the pencil to rename it or change its
  color (names must stay `#tag`-compatible: letters, digits, `_`, `-`)
- Hover a todo row for pencils to edit its text and due date by mouse
- Due-date colors: **red** = overdue, **yellow** = due later today or on the
  next working day before 12:00 (a day without a time: today)
- A due date that is already over as you type it — a full date with the wrong
  year or day, `today 9am` in the afternoon, `yesterday`, `10 Oct` on 11 Oct —
  is shown in red
  with "in the past" in the quick-add chip and the `D` editor's preview. It is
  only a nudge for a likely typo: saving works as usual. A plain `today` is
  fine

### Notes

- Every todo can carry longer notes — free text, links, instructions — hidden
  in the list by default. A `≡` marker shows next to todos that have one.
- `Space` (or clicking `≡`) expands the note below the row; URLs are
  clickable and open in the browser. `N` (or the pencil in the panel) edits;
  `Ctrl+Enter` saves, saving an empty note removes it. Done view shows notes
  read-only.

### Full-size view

For the big picture, press `L` in the popup (or pick **Show full list** in the
tray menu). The list grows to fill the screen it's on, keeping the current
view and filters, and shows every todo with its full text and notes. `L` or
`Esc` shrinks it back to the small popup; like the popup, it also hides when
you click elsewhere.

- Todos from a data source show a lock; clicking it opens the item
- View only, as the pill at the top says: nothing here changes your todos.
  Go back to the small popup to edit. Pressing an edit key (`Enter`, `E`,
  `D`, `C`, `N`, `Del`) or clicking a todo's circle briefly shows
  "View only — press L to edit". Edits from quick-add show up right away
- `Tab`, `T` and `F` switch views and filters just like in the popup
- Scroll with the mouse wheel, `↑` / `↓` (or `j` / `k`), `PgUp` / `PgDn`,
  `Space` and `Home` / `End`
- `Ctrl+P` (or the **Print** button) prints the current view, or saves it as
  PDF, with its filters as heading. Overdue and soon-due todos are marked in
  text, so the printout works in black and white. The browser's own header
  and footer (date, URL) are left out, whatever the print dialog says

### External data sources

Purser can show items from other systems, such as Jira issues, as read-only
todos with a gray lock. A data source is a command, configured in
`sources.json` in the config folder, that prints the items as JSON. A Jira
Cloud script ships with Purser. `O` opens an item in the browser, `C`
changes its category, and `F5` refreshes all sources.

Setup, the JSON output format and how to write your own source:
[docs/data-sources.md](docs/data-sources.md).

## Data

SQLite database in the app data directory
(`%APPDATA%\com.sschaefer.purser\purser.db` on Windows).

New versions may extend the database (data sources added a table and three
columns). An older version fails to open a database that a newer one has
extended, so going back to an older version needs a copy of `purser.db` from
before the update.

## Autostart

Release builds register themselves to start with Windows on first launch
(silently, via `--autostart`); afterwards the Settings choice decides. If the
entry starts another exe — a moved install, or a dev build that was registered
earlier — a release build points it at itself again. Dev builds never
auto-enable it and leave the setting alone: autostarting one after login
would only show the webview's "localhost refused to connect", because its
pages come from the Vite dev server.

## Linux notes

Wayland compositors don't let applications grab global shortcuts, so on
GNOME/KDE Wayland the two hotkeys won't fire (X11 works). Instead, bind these
commands in your desktop environment's keyboard settings:

```
purser --quick-add     # open the quick-add popup
purser --toggle-list   # toggle the todo list
```

The app is single-instance: running these commands forwards the flag to the
running instance.

## Development

```
npm install
npm run tauri dev      # run with hot reload
npm run check          # svelte-check: type-check .svelte and .ts files; warnings fail too
npm run lint           # eslint: unused code, floating promises, Svelte pitfalls
npm test               # vitest: unit and component tests (src/**/*.test.ts)
npm run coverage       # the same, with the coverage report and the 90% gate
npm run tauri build    # produce NSIS installer (Windows)
```

Requires Rust via [rustup](https://rustup.rs) (MSVC toolchain on Windows) and
Node. CI uses exactly the versions pinned in `src-tauri/rust-toolchain.toml` and
`.nvmrc`. rustup installs the pinned Rust version by itself when you run cargo
in `src-tauri`. Any Node version that `package.json` allows works locally; the
tests need `node:sqlite`. Dependabot proposes Rust updates; bump `.nvmrc` by hand.

Main only takes pull requests, and every pull request must pass the `CI`
workflow before it can be merged. It runs on Windows and Linux:

```
npm run check
npm run lint
npm run build
npm run coverage
cd src-tauri           # so that cargo uses the pinned Rust version
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo build --locked
cargo test --lib --locked
```

Run `cargo fmt` in `src-tauri` before committing; clippy warnings are errors in
CI. The installer is only built by the `release` workflow (see below).

**Tests.** Frontend tests sit next to the file they cover
(`src/lib/parse.test.ts` tests `src/lib/parse.ts`) and run with vitest:
`npm test`, `npm run test:watch`, or one file with
`npx vitest run src/lib/import.test.ts`. The import tests read the files in
`samples/import`. Component tests are named `*.svelte.test.ts` and run in
jsdom with Testing Library; everything else runs in plain Node. No test needs
the Tauri backend: `src/test/ipc.ts` answers `invoke` calls and delivers
events in memory. It also fails a test whose code calls a command or passes
arguments that `src-tauri/src/lib.rs` doesn't declare, so a rename on one
side only is caught. `src/test/sqlite.ts` runs the SQL plugin's queries
against Node's built-in SQLite with the schema from `src-tauri/migrations/`.
`npm run coverage` fails when lines, statements, functions or branches drop
below 90%; CI runs it and shows the totals in the job summary. Keep the pure
decisions (key mapping, completion, filters) in `src/lib/` and test them
there, so the components stay thin. Rust unit tests live in `src-tauri/src/tests.rs`:
`cargo test --lib` in `src-tauri`, one test with
`… -- read_settings_file`. CI measures their coverage on Linux with
[`cargo llvm-cov`](https://github.com/taiki-e/cargo-llvm-cov) and shows it in
the job summary; it fails below 20% of lines. Date tests run in `Europe/Berlin`
(set in `vitest.config.ts`) with the clock frozen at Sun 11 Oct 2026 13:02:05 via
`freezeAt`, so results do not depend on the machine's zone or the weekday.

### Releasing

Releases are built by the `release` GitHub workflow. Main only takes pull
requests, so the bump goes through one: on a branch, set the version in
`src-tauri/tauri.conf.json`, `package.json` and `src-tauri/Cargo.toml`
(and refresh both lock files), open a pull request and merge it. Then tag the
merge commit on main and push the tag:

```
git checkout main && git pull
git tag v0.5.0
git push origin v0.5.0
```

The workflow builds the installer, signs it for the updater and attaches the
installer, the `.sig` file and `latest.json` to a **draft** release. Write the
release notes there ("Generate release notes" lists the merged pull requests)
and publish the draft to roll the version out — installed apps read
`releases/latest/download/latest.json`.

Updates are signed with a key pair created by `npm run tauri signer generate`.
The public key lives in `tauri.conf.json`; the private key is the repository
secret `TAURI_SIGNING_PRIVATE_KEY` (plus `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
if it has one). Keep a copy of the private key somewhere safe: without it no
installed version can accept an update again. A local `npm run tauri build`
needs the same key in the `TAURI_SIGNING_PRIVATE_KEY` environment variable
(or its path in `TAURI_SIGNING_PRIVATE_KEY_PATH`), because
`createUpdaterArtifacts` is on.

#### Testing an update without affecting users

Tags with a pre-release suffix (`v0.4.1-beta.1`) are marked as pre-release
when the draft is published. Installed apps follow `releases/latest`, which
skips pre-releases, so nobody else sees them. To make one installation look
at a pre-release instead, add to its `settings.json`
(`%APPDATA%\com.sschaefer.purser\settings.json`, with the app closed):

```json
"updateEndpoint": "https://github.com/hel800/purser/releases/download/v0.4.1-beta.2/latest.json"
```

A full dry run: release `v0.4.1-beta.1` and install it, set `updateEndpoint`
to the `v0.4.1-beta.2` manifest, release `v0.4.1-beta.2`, start Purser and
use tray → **Check for updates…**. Remove the entry afterwards.

## Notes
Developed with the support of AI (Anthropic Claude Code)

## License

[MIT](LICENSE)
