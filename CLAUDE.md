# CLAUDE.md — Markdown CFG (MarkdownCFG)

Project rules for Claude. The workspace rules in `..\CLAUDE.md` also apply.

## What it is

A lightweight Markdown reader/editor for network engineers: editor on the left,
live preview on the right, highlighting for ` ```cisco `, ` ```junos ` and ` ```bash ` blocks.

- **Names:** display name **Markdown CFG**; one-word form **MarkdownCFG** for the
  .exe, folder and repo (`github.com/confignomad/MarkdownCFG`). Cargo package
  name is `markdown-cfg` (Cargo convention); the binary is `MarkdownCFG`.
  Formerly "md-reader" (settings are copied over from the old name on first run).

- **Stack:** Rust (edition 2024), egui/eframe 0.37 with the `glow` renderer,
  egui_commonmark, rfd, serde + toml, image; build-only: winresource (MIT, Windows)
- **Targets:** Windows and Linux (macOS low priority)
- **Goals:** small .exe, low RAM, fast startup, few dependencies. Ron is learning
  Rust: comment the code so it can be followed line by line.
- **License:** MIT. Every dependency must be on the `deny.toml` allow-list
  (`cargo deny check licenses`).

## Build and test

```
cargo run               # debug build + run
cargo test              # unit tests (highlighter, fence splitter, toolbar, theme)
cargo clippy            # must be warning-free
cargo build --release   # target\release\MarkdownCFG.exe
```

Ron builds from Sublime Text (Cargo build system, Ctrl+B).

## Conventions

- Version lives only in `Cargo.toml`; the About box reads it at compile time.
  First draft date (About box): Sunday, November 29, 2026.
- `cisco` is one tag for IOS, IOS-XE, NX-OS and ASA. Keep it KISS.
- Example addresses: RFC 1918 for IPv4, `2001:db8::/32` for IPv6 only.
- Highlight colors live in `theme.toml` next to the exe (created on first run,
  git-ignored). Zoom and window size are saved by eframe persistence.
- Toolbar actions are pure functions in `src/format.rs` with tests; egui
  plumbing stays in `src/editor.rs`. Editor highlighting lives in `src/md_style.rs`.
- UI conventions (Ron is big on UX): standard menu order, File · View on the left,
  ⓘ at the far right. Don't lock the window size.
- egui's built-in fonts have no emoji/symbol glyphs (we skip the emoji fonts to stay
  small): draw icons by hand (see `about::info_button`) or use text labels.
- App icon = Ron's personal brand mark (assets/). Keep the core mark unchanged.

## Roadmap

- v0.1: split view, open/save, cisco/junos highlighting, editable colors
- v0.2: toolbar, zoom, unsaved-changes prompt, About menu
- v0.4.2: saving theme.toml applies colors; old theme.toml auto-upgraded (header +
  missing keys, user values kept); start page titled "Welcome"; any non-category
  name under [code] (or in an optional [words] section) colors that exact word;
  invalid hex values are reported in the status bar
- v0.4.1: title/focus fixes, empty-document hints, no full paths in the status
  bar (keeps usernames out of screenshots), corrected welcome examples
- v0.4: renamed to Markdown CFG; bash/sh/shell blocks (own highlighter in
  `src/bash.rs`; syntect measured at +1.5-1.8 MB and ~70x slower, so we write
  small highlighters per language instead)
- v0.3: File · View menu + ⓘ tabbed About (no Help menu, by Ron's choice),
  editor Markdown highlighting, Image button, app icon, divider 25-75%,
  solid always-visible scroll bars, min window 800x500 (window stays resizable)
- Next: Python blocks (maybe), recent files, light/dark themes, color picker screen, tables and
  task lists, more code languages, links between local .md files, outline
  panel, find and replace, "publish check" for public IPs
