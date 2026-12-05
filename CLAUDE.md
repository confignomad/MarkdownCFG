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
  egui_commonmark, pulldown-cmark (its parser, for table cells), rfd, serde + toml, image,
  spellbook (MPL-2.0, spell check - file-level copyleft, use it unchanged); build-only: winresource (MIT, Windows)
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
- Highlight colors live in `theme.toml` in the per-user settings folder
  (`eframe::storage_dir(APP_ID)`, Windows `%APPDATA%\MarkdownCFG\data`) since v1.2 - never
  next to the exe, so it runs from read-only folders. Not created until colors are saved
  (or Edit theme.toml); built-in defaults until then. A v1.1 file next to the exe is
  copied over once (`Theme::load`), the original left alone. Zoom and window size are saved by eframe persistence.
- Toolbar actions are pure functions in `src/format.rs` with tests; egui
  plumbing stays in `src/editor.rs`. Editor highlighting lives in `src/md_style.rs`.
- Publish check (`src/publish.rs`): generic rules only (public IPs, AS numbers, secrets,
  the hostname/domain a config sets). Never put work- or employer-specific terms in this
  public app. Its address rules mirror `..\_tools\prepush_check.py`; keep them in step.
  All stand-ins come from `Plans` (one per real value, same everywhere). Scrub
  everything + note is ONE undo step. The note is a Markdown Note box (`publish::with_note`).
- Text size (`app.text_size`, View > Text size, status bar): editor sizes come from it
  (`editor::code_size`, heading multipliers); the preview sets its own `ui` text styles
  and text color in `preview::use_text_size`, never the global style. Keep the two panes
  matching: size, color, and code line spacing (`editor::LINE_SPACING`).
- Tests that need public IPs or secret-looking strings build them at run time
  (`v4([..])`, keyword in a variable), so no literal public address or credential is
  ever in the source: the pre-push check must stay clean on `.rs` files too.
- UI conventions (Ron is big on UX): standard menu order, File · Edit · View · Tools on the
  left, Editor · Split · Preview switch + ⓘ at the far right. Don't lock the window size.
  Related toolbar actions share a dropdown (List, Quote) to keep the toolbar short.
- Layouts (`app::Layout`): text-changing shortcuts are disabled in Preview only.
- Light/dark: View > Theme (Dark / Light / Follow system). Editor Markdown colors are
  in `editor::md_color` (anything new with a color needs a dark and a light shade).
  Code blocks are terminal style in BOTH themes: theme.toml `[code]` only (v0.5's
  `[code_light]` was dropped). Title bar/border are derived from `background`.
- Code block indent is display-only (preview `CODE_INDENT`, editor `CODE_INDENT` as
  LayoutJob leading space). Never indent fences in the text: 4+ spaces breaks them.
- It's a Markdown editor (v1.2, Ron's call): only .md files are ever written. Any other
  file opens as a new note (`app.source` = the original, `path` = None until saved):
  `file_ops::as_note` wraps it in one fence tagged by `file_ops::fence_tag` (extension,
  or `file_ops::sniff` on the text for .txt / no extension; prose .txt comes in as is,
  .log and unknown extensions get a plain fence). Save suggests `note_path` (same name,
  .md) with a dialog title saying the original isn't changed; `save_to` refuses any
  non-.md target except theme.toml. No config mode, no language picker: the tag in the
  editor is the language. The preview is display only - never put editing in it.
- Toolbar menus take the keyboard and egui stops drawing the selection: while a popup
  is open, `editor::show` paints `kept_selection` (app's `last_selection`) into a copy
  of the galley (`paint_text_selection`).
- Spell check (`src/spell.rs`): en_US Hunspell dictionary in assets/dict (SCOWL, built
  in with include_str!, loaded on a background thread at startup). Prose only - `words()`
  skips code, links, URLs, tags and technical-looking tokens; `TECH_WORDS` must stay
  sorted (a test checks). Added words are saved in eframe storage ("spell_words"), not
  a file. The editor paints the wavy lines (`editor::spell_lines`, visible rows only)
  and puts suggestions at the top of the right-click menu (`look.spell_hit`).
- Document map (`editor::document_map`): rows come from the galley (`map_rows`, built
  with the cached galley), so the map lines up with wrapping and heading sizes. A click
  sets `look.map_jump`, applied as the scroll offset next frame.
- Tables: egui_commonmark ignores column alignment, so `preview::push_markdown` cuts
  tables out of Markdown pieces (`Segment::Table`, header + |---| row after a blank line or
  heading, up to the next blank line) and `preview::table` draws them in a Grid, each cell
  in an aligned layout, inline Markdown via pulldown-cmark (`table_cell`, one Label per
  cell so it can be aligned). Table > Align column = `format::align_column` (changes only
  that column's |---| cell). CSV cells are split by `format::split_row` (quotes, "").
- README "What Markdown CFG writes, and where" + "Why TOML?" + the dependency table: Ron
  wants full transparency (MIT spirit). Keep them true when files, folders or
  dependencies change.
- Every fenced block is drawn as a terminal block; the known languages get colors,
  other languages plain text. The editor paints its own background + code bands into
  a reserved shape slot under the TextEdit (`editor::code_bands`).
- Text edits made by the app (toolbar, Replace) go through `record_edit` in app.rs
  so Ctrl+Z / Ctrl+Y can undo them.
- A toolbar button takes the keyboard from the editor, and the selection goes with
  it: `editor::show` reports the selection only while the editor has focus, app.rs
  keeps the last one in `last_selection`, and `editor::apply` uses that when the
  editor isn't focused. Without it every selection-based action (Bold, fence,
  Table > From selection) acted on an empty range at the end of the file.
- Right-click menu (`editor::context_menu`, handled in `app::menu_item`): egui's
  TextEdit moves the cursor on ANY mouse button and keeps dragging it while the button
  is held, so `editor::show` saves the selection at the right-click and restores it
  every frame until release (`EditorLook::right_click_kept`). Pressing on a menu item
  takes focus from the TextEdit, which drops its selection, so the menu works from the
  selection saved at the right-click (kept until the menu closes) and puts it back
  before sending `ViewportCommand::RequestCut/Copy/Paste` (the exact path of Ctrl+X/C/V).
  The editor tests drive this through real egui frames (`tests::Harness`).
- egui's built-in fonts have no emoji/symbol glyphs (we skip the emoji fonts to stay
  small): draw icons by hand (see `about::info_button`) or use text labels.
- App icon = Ron's personal brand mark (assets/). Keep the core mark unchanged.

## Roadmap

The README's Roadmap section is the source of truth (Released table + Planned list);
keep it updated with each release.

- Released: v0.1 → v1.0.0 (see README). v1.0.0 = config files open as configs
  (`DocKind`), publish check scrubs hostnames/domains/SNMP/secrets + note, matching and
  adjustable text size, right-click menu, Break/Shift+Enter, ^M and BOM fixes.
  v0.9.2 = fix: the Linux build is made on
  ubuntu-22.04, not ubuntu-latest - a Rust binary needs the glibc it was built on,
  and latest moved to 2.43, past Ubuntu 24.04's 2.39. v0.9.1 = fix: toolbar actions act on the
  selection again (see the note about `last_selection` above). v0.9.0 = yaml/json blocks (src/data.rs),
  publish check reads BGP AS numbers (RFC 5398 64496-64511) and can add a note
  citing RFC 5737/3849/5398, heading sizes spread out in both panes (egui_commonmark
  squeezes them between the Body and Heading styles, so app::heading_sizes raises
  Heading to 28), View > Preview follows the editor.
  v0.8.0 = preview scrolls with the editor
  and only draws what's on screen, Windows image paths, GitHub builds the .exe
  (.github/workflows/build.yml - it also fails if the .exe needs vcruntime140).
  v0.7.0 = outline panel, links to local
  .md files, reference links across blocks, fences indented under a list item,
  both panes back to the top on open. v0.6.0 = publish check, ```show blocks,
  Table dropdown, Tools menu. v0.5.2 = terminal code blocks, new toolbar
  items, Editor/Split/Preview layouts. v0.5.0 = find/replace, light theme,
  color picker, recent files, numbered-list button, Edit menu. v0.5.1 = softer
  light theme, darker buttons and menu row (shades are constants in theme.rs).
- Known limitation: the preview splits the document at cisco/junos/bash fences, so
  text continuing a list item after a block (and a list nested after one) comes out
  at the left margin. Reference links across blocks and fences indented under a list
  item are handled (`preview::link_definitions`, `preview::ListIndent`); the rest
  needs a code-block hook, which egui_commonmark 0.26 doesn't have. The same split
  blocks scroll sync and `viewport_cache` for long files.
- Already works via egui_commonmark: tables, task lists, strikethrough.
- Next (v0.8): scroll sync and preview culling are done, and neither needed the
  code-block hook: `preview::PreviewState` remembers where each piece landed and
  both work from that map. Left: typing in a long file lays the whole
  document out again (~27 ms on 4,000 lines). Measured: with the font held the
  same, no-Markdown and 480-code-block files of equal size cost 1.00s vs 1.07s
  for 40 keystrokes, so our styling (md_style, build_job) is ~7% - optimising it
  is not worth it. The rest is egui laying out every line; the fix would be to
  lay out only what's visible, which egui's TextEdit doesn't do. Monospace is
  ~15% cheaper than the proportional font (1.00s vs 1.17s).
- v1.1.0 (released): ```python (src/python.rs, reads the whole block so """docstrings""" span
  lines) and ```jinja / .j2 (src/jinja.rs: Cisco colors first, then the tags overlaid;
  {# #} can span lines). .j2 notes are written as {# #} so they never render into a
  config. The publish check also reads `password = "..."` / `password: ...` in code.
  View > Preview follows the editor is now off by default (smoother scrolling; a saved
  choice still wins). HTML/PDF export is dropped for now (Ron's call).
- v1.2.0: Markdown editor first - configs open as notes in a tagged fence, only .md is
  saved, config mode / language picker / comment-style notes removed, preview display
  only, selection stays painted while a toolbar menu is open, ``` retags / Clear unfences
  the block the cursor is in, spell check, document map.
- v1.3.0: Table > Align column (preview draws tables itself), quoted CSV cells, About box
  logo, README transparency sections. Nothing scheduled after it; ideas in the README.
- No colour/highlight feature: Markdown has no syntax for it, and egui_commonmark
  renders inline HTML as plain text (only block HTML gets render_html_fn), so
  <mark> would show its tags in our own preview. Tried and dropped, v0.9.
