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

Standalone: `.cargo/config.toml` sets `+crt-static` for the Windows msvc target, so
the release .exe needs no vcruntime140.dll. Check after build changes: the .exe must
not import `vcruntime140.dll` or the Universal CRT DLLs. A RUSTFLAGS env var overrides it.

## Conventions

- Version lives only in `Cargo.toml`; the About box reads it at compile time.
  First draft date (About box): Sunday, November 29, 2026.
- `cisco` is one tag for IOS, IOS-XE, NX-OS and ASA. Keep it KISS.
- Example addresses: RFC 1918 for IPv4, `2001:db8::/32` for IPv6 only.
- Highlight colors live in `theme.toml` next to the exe (created on first run,
  git-ignored). Zoom and window size are saved by eframe persistence.
- Toolbar actions are pure functions in `src/format.rs` with tests; egui
  plumbing stays in `src/editor.rs`. Editor highlighting lives in `src/md_style.rs`.
- UI conventions (Ron is big on UX): standard menu order, File · Edit · View on the
  left, ⓘ at the far right. Don't lock the window size.
- Light/dark: View > Theme (Dark / Light / Follow system). Editor Markdown colors are
  in `editor::md_color`; code block colors come from theme.toml `[code]` (dark) and
  `[code_light]` (light). Anything new with a color needs both.
- Text edits made by the app (toolbar, Replace) go through `record_edit` in app.rs
  so Ctrl+Z / Ctrl+Y can undo them.
- egui's built-in fonts have no emoji/symbol glyphs (we skip the emoji fonts to stay
  small): draw icons by hand (see `about::info_button`) or use text labels.
- App icon = Ron's personal brand mark (assets/). Keep the core mark unchanged.

## Roadmap

The README's Roadmap section is the source of truth (Released table + Planned list);
keep it updated with each release.

- Released: v0.1 → v0.5.1 (see README). v0.5.0 = find/replace, light theme,
  color picker, recent files, numbered-list button, Edit menu. v0.5.1 = softer
  light theme, darker buttons and menu row (shades are constants in theme.rs).
- Known limitation: the preview splits the document at cisco/junos/bash fences, so
  an indented fence inside a list item breaks the list and reference links don't
  resolve across a block. egui_commonmark 0.26 has no code-block hook; fix later.
- Already works via egui_commonmark: tables, task lists, strikethrough.
- Next (v0.6): publish check (public IPs → flag, IPv6 → 2001:db8::/32), ```show blocks,
  table template button.
- v0.7: outline panel, links between local .md files, scroll sync, speed for long
  files, and the preview-splitting limitation above.
- Later: python blocks, HTML/PDF export, GitHub release downloads.
