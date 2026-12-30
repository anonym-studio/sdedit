<h1 align="center"><img src="assets/img/readme-header.png" alt="sdedit: A desktop workspace for CLI agents" width="100%"></h1>

<p align="center"><strong>English</strong> | <a href="docs/README_JA.md">日本語</a></p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT"></a>
</p>

sdedit is a desktop app for viewing, editing, and previewing code while CLI-based AI agents run in multiple terminals.

> **This branch is `v0.2.0`, which is in development and not released.** It is a rewrite in Rust with [GPUI](https://www.gpui.rs/) and [libghostty](https://github.com/ghostty-org/ghostty), for **macOS only**. There are no Windows or Linux builds of `v0.2.0`.
> The released app is `v0.1.x` (Tauri). For it, see the [releases](https://github.com/anonym-studio/sdedit/releases/latest) and the [online manual](https://anonym-studio.github.io/sdedit/en/manual/).
> **Verification**: automated tests pass and part of the screen behavior has been checked on an Apple Silicon Mac. Intel hardware, signing and notarization, notifications, real agents, and importing real user data have not been verified. See [the check record](docs/test_results/2026-12-31_macOS.md) (Japanese).

## Features

- **Tabs and panes**: terminals, editors, search, Git changes, problems, and settings are tabs. Drag them to split and reorder, maximize a pane, and group tabs by task.
- **Terminals**: libghostty terminals with scrollback search, `⌘click` on URLs and file paths, and a header showing the state (running, waiting, completed, error, or idle), branch, worktree, listening ports, and agent usage.
- **Editor**: syntax highlighting, multiple cursors, folding, `.editorconfig`, auto save, a backup of unsaved content, and comparison when a file changed both outside and inside the app.
- **Language features**: TypeScript / JavaScript through the bundled TypeScript 7 language server; Rust and Python through `rust-analyzer`, Pyright, or basedpyright that you have installed.
- **Git**: status marks, unified and side-by-side diffs, staging, commit, branches, fetch / pull / push, history, blame, and conflict resolution. Git does not run in a folder until you trust it.
- **Agents**: the `wsctl` control CLI, the bundled `wsctl-terminals` skill, hook templates, line comments and selections sent to a terminal, and usage limits of Claude Code, Codex CLI, and Antigravity CLI.
- **Preview**: Markdown and images (PNG, JPEG, GIF, WebP, BMP, ICO, AVIF).
- **Display**: English and Japanese, and color themes for the UI, editor, and terminal.

## Requirements

- macOS 13.0 or later, Apple Silicon or Intel.
- `git` for the Git features.

## Install

No build of `v0.2.0` is published. Build it from source (below). The planned distribution is one `sdedit.app` for Apple Silicon and Intel, containing `wsctl`, signed with a Developer ID and notarized.

The app bundle is about 214 MB (54 MB zipped), mostly because it includes the TypeScript language server.

## Build from source

Requirements:

- Xcode Command Line Tools (`xcode-select --install`)
- Rust stable (`rustup`)
- [Zig](https://ziglang.org/download/) 0.17.0, on `PATH` or given with `ZIG=/path/to/zig`
- Network access on the first build (Ghostty sources, crates, and the TypeScript package)
- Node.js 22.x (22.12 or later) for `npm run check` and the bundle script

```sh
cargo run --manifest-path native/Cargo.toml -- /path/to/project   # run a development build
cargo build --manifest-path cli/Cargo.toml --target-dir native/target   # put wsctl next to it
sh scripts/bundle-native.sh             # sdedit.app for this Mac (ad hoc signed)
sh scripts/bundle-native.sh universal   # Apple Silicon and Intel
npm ci && npm run check                 # all checks
```

The bundle is written to `native/target/bundle/sdedit.app`. A development build does not include TypeScript; it uses `tsc` 7 or later from `PATH`.

## Usage

### Open a folder

- Choose **Open Folder** (`⌘O`) or a recent folder, or pass paths on the command line. Files accept a line and column: `sdedit src/main.ts:42:1`.
- **Install the sdedit Command…** adds the command in `~/.local/bin` or `/usr/local/bin`.
- **New Window** (`⌘⇧N`) opens another window. Terminals, Git trust, and `wsctl` are separate per window.
- Layouts are saved per folder, and the previous windows are reopened at startup.

### Panes and tabs

- Drag a tab to split or reorder. `⌘⇧M` maximizes or restores the pane. `⌥⇧` + arrow moves the tab.
- Close a tab with its `×` or `⌘W`. `⌘⇧T` reopens a closed tab.
- Tab groups keep separate sets of tabs. Switch with `⌘⌥←` / `→`, `⌘1`–`9`, or by name with `⌘⇧E`.

### Terminals and `wsctl`

- Add a terminal from the toolbar or the command palette (`⌘⇧P`).
- `wsctl` is on `PATH` in the app's terminals and `APP_PANE_ID` holds the terminal ID. It offers `ping`, `list`, `status`, `wait`, `open`, `split`, `notify`, `hook`, `statusline`, and `send`.
- `send --enter` works only on a terminal you allowed. The control commands can be turned off in Settings.
- **Agent Integration** shows hook templates and installs the `wsctl-terminals` skill.

### Git

- Nothing runs `git` in a folder until you choose to trust it. Trust is revoked in Settings.
- **Git Changes** (`⌘⇧G`) shows the files and diffs. Select two files in the Explorer to compare them.

### Language servers

- A server starts only after you allow it for the folder, because it can run code in the project.
- TypeScript / JavaScript offers diagnostics, completion with auto import, hover, signature help, quick fixes (`⌘.`), definition (`F12`), references (`⇧F12`), rename (`F2`), and formatting (`⇧⌥F`).

## Moving from `v0.1.x`

1. In a `v0.1.x` version that has **Export Data for the Next Version** (not yet released), run that command.
2. In `v0.2.0`, run **Import from sdedit 0.1…** from the command palette.

Settings, key assignments, recent folders, trusted folders, layouts, unsaved content, and comments are imported. The data of `v0.1.x` is only read. This has been tested with temporary data, not with real user data.

`v0.2.0` keeps its data in `~/Library/Application Support/sdedit-native`.

## Differences from `v0.1.x` and current limitations

- macOS only.
- No Go to Symbol in a file.
- The Explorer selects several items with `⌘click`; there is no range selection, and a recent folder cannot be removed from the list.
- The indent width cannot be changed from the status bar.
- A change in the editor is reverted from the context menu, not by clicking the gutter mark.
- Links with spaces inside quotes or split across lines cannot be `⌘click`ed in terminals.
- Keyboard shortcut export and import use the clipboard.
- UTF-8 files only. Files over 1 MiB are read-only and show the first 1 MiB.
- No extensions or plugins and no automatic updates.

## Keyboard shortcuts

Default keys. Change them in **Keyboard Shortcuts**.

| Action | Keys |
| --- | --- |
| Command palette | `⌘⇧P` |
| Open by name (`file:line:col`) | `⌘P` |
| Open folder | `⌘O` |
| New file / Save / Save As / Save All | `⌘N` / `⌘S` / `⌘⇧S` / `⌘⌥S` |
| Close tab / Reopen closed tab | `⌘W` / `⌘⇧T` |
| Close window / New window / Quit | `⌘⇧W` / `⌘⇧N` / `⌘Q` |
| Next / previous tab | `⌃Tab` / `⌃⇧Tab` |
| Previous / next pane | `⌥PageUp` / `⌥PageDown` |
| Move tab | `⌥⇧` + arrow |
| Maximize or restore pane | `⌘⇧M` |
| Back / forward | `⌃-` / `⌃⇧-` |
| Search / Git Changes | `⌘⇧F` / `⌘⇧G` |
| Tab group 1–9 / by name | `⌘1`–`9` / `⌘⇧E` |
| Word wrap | `⌥Z` |
| Editor font larger / smaller / reset | `⌘=` / `⌘-` / `⌘0` |
| Show or hide the sidebar | `⌘B` |
| Settings | `⌘,` |
| Go to line / Duplicate line | `⌃G` / `⌘⇧D` |
| Markdown preview to the side | `⌘⇧V` |
| Add a comment / Send selection to a terminal | `⌘⌥M` / `⌘⌥Enter` |
| Next notification | `⌘⇧J` |
| Terminal: copy / paste / select all / find | `⌘C` / `⌘V` / `⌘A` / `⌘F` |

## Repository

| Path | Contents |
| --- | --- |
| `native/` | The `v0.2.0` app |
| `core/` | UI-independent logic (`sdedit-core`) |
| `cli/` | `wsctl` and its protocol |
| `src/`, `src-tauri/` | The `v0.1.x` app, kept until `v0.2.0` is released |
| `docs/` | Documents ([index](docs/README.md), Japanese) |

Changes are in the [changelog](CHANGELOG.md) (Japanese). See [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md) before contributing.

## License

Released under the [MIT License](LICENSE). The app bundle includes the licenses of its dependencies.
