# Markdown CFG

First draft: Sunday, November 29, 2026

A lightweight Markdown reader/editor for network engineers.
Editor on the left, live preview on the right, with syntax highlighting
for Cisco, Junos, Bash, Python, Jinja, YAML, JSON and pasted `show` output, spell
check, and tables you can line up left, center or right. Open a config
(`.cisco-ios`, `.cfg`, `.txt`, `.sh` ...) and it becomes a Markdown note with the
config in a tagged code block - the config file itself is never changed.

**Before you share a document, run the publish check** (Tools menu, or
Ctrl+Shift+P). It finds every public IP address and BGP AS number, the
device's hostname and domain (everywhere they appear), the SNMP location and
contact, and every password, key, community string and hash, and shows you
each one with its line. **Scrub everything** swaps them all in one go: the
addresses, AS numbers, hostnames and domains for the values the RFCs set
aside for documentation, the rest for `{{ placeholders }}` - so a real config
becomes an example you can publish. Secret values are never displayed, and a
"Scrubbed for publishing" note can say what was replaced and why.

![Markdown CFG: editor on the left, live preview on the right](assets/Screenshot.png)

Written in Rust with [egui](https://github.com/emilk/egui). Runs on Windows
and Linux (macOS should work but isn't tested). MIT licensed.

## Download

Ready-made builds come from GitHub, so you don't need Rust installed:

- **Releases:** the [Releases page](https://github.com/confignomad/MarkdownCFG/releases)
  has `MarkdownCFG.exe` (Windows) and `MarkdownCFG-linux`.
- **Any commit:** Actions tab > **Build** > *Run workflow*, then download the
  build from that run.

The Windows `.exe` has the C runtime built in, so it starts on a PC with no
Visual C++ Redistributable installed - the build checks that every time.

**The `.exe` isn't code-signed yet**, so Windows SmartScreen shows an "unrecognized
app" / unknown publisher warning the first time you run it. Choose **More info > Run
anyway** if your PC allows it. On a work PC with stricter controls (Smart App Control,
AppLocker / WDAC, Defender ASR rules), ask IT to allow it rather than working around a
block. Every build is made by GitHub Actions from the source in this repo; you can see
the run for each release in the Actions tab.

## Features (v1.3.0)

- **Publish check** (Tools menu, Ctrl+Shift+P): before you share a document, lists every
  public IPv4 and IPv6 address and every password or secret (enable secret, username ...
  secret, snmp-server community, key 7, Junos hashes, `password=...` and in scripts
  `password = "..."` / `api_token: ...`, private keys), with
  its line and a **Go to** button, and every BGP AS number that belongs to somebody.
  Secret values are never shown. Public IPv6 converts to `2001:db8::/32` (subnet and host
  kept, RFC 3849); public IPv4 to `192.0.2.x`, `198.51.100.x` and `203.0.113.x`, one per
  /24, keeping the last octet (RFC 5737); public AS numbers to 64496-64511 (RFC 5398),
  the same stand-in each time so a diagram still reads. Convert one or all; Ctrl+Z undoes
  it. Private, CGNAT, loopback, link-local, multicast and documentation addresses, masks
  and wildcards are skipped, as are private (RFC 6996) and documentation AS numbers.
  It also finds the **hostname** (`hostname`, Junos `host-name`) and **domain name**
  (`ip domain name`, `domain-name`) a config sets, and every other place they appear -
  prompts like `CORE-SW1#`, descriptions, comments - and replaces them with `EXAMPLE-SW01`,
  `EXAMPLE-SW02`... and `example.net` / `example.org` (RFC 2606). Secrets are replaced with
  a `{{ secret }}` placeholder, and `snmp-server location` / `contact` (Junos `snmp
  location` / `contact`) - usually a street address or a person - with
  `{{ snmp_location }}` / `{{ snmp_contact }}`. Factory names (Switch, Router), `EXAMPLE-...` and
  `{{ placeholders }}` are left alone.
  **Scrub everything** replaces all of it in one go (one Ctrl+Z puts it back). With
  **Add a note saying what was scrubbed** ticked (the default), a note goes at the top:
  a Note box listing what was replaced and the RFC behind each example value. Once the
  note is in, its button and checkbox grey out.
- **Spell check** (View > Spell check, on by default): misspelled words get a red wavy
  underline in the editor. Right-click one for suggestions, **Add to dictionary** (kept
  between runs) or **Ignore** (until you close the app). Only prose is checked: code
  blocks, `inline code`, links and URLs are skipped, and so is anything that looks
  technical - ACRONYMS, mixedCase like IPv6, and words with digits, dots, slashes or
  underscores (Gi0/1, switch.cfg, site_id). Common networking words (subnet, VLAN,
  hostname, loopback ...) are known. US English; the word you're typing isn't flagged
  until you move off it.
- **Document map** (View > Document map, on by default): a zoomed-out view of the whole
  document on the editor's right edge - headings in blue, code blocks as dark bands, and
  a box showing what's on screen. Click or drag it to scroll.
- **Outline panel** (View > Outline panel, remembered): every heading in the document
  down the left, indented by level. Click one to jump to it - the editor scrolls there
  and puts the cursor on it. A `#` inside a ` ```bash ` block is a shell comment, not a
  heading, so it stays out of the list.
- **Links between your own files:** click `[text](notes.md)` in the preview and that
  file opens here instead of in the browser. Relative to the file you're in, so
  `sub/switch.md` works; `http`, `mailto` and `#heading` links still go where they did.
  A link to a file that isn't there says so in the status bar.
- **The preview can follow the editor:** turn on View > Preview follows the editor
  and the preview keeps pace as you scroll the editor, showing the same part of the
  document. It's off by default, because each pane scrolls more smoothly on its own.
- **Three layouts:** Editor only, Split (editor left, live preview right; drag the
  divider, each side keeps at least 25%), or Preview only. Switch with the
  Editor · Split · Preview buttons at the top right, the View menu, or Ctrl+1 / 2 / 3
  (remembered). In Preview only, editing shortcuts are off and Ctrl+F goes back to Split.
- **Editor highlights Markdown as you type:** larger headings, dimmed `**` / `#` markers,
  colored links and list bullets, and code blocks in their language's colors.
  View > Monospace editor font switches all text to monospace (remembered).
- **Formatting toolbar:** **B**old, *I*talic, ~~S~~trikethrough, `<>` inline code,
  **Aa** heading sizes, **```** code fence (bash, cisco, jinja, json, junos, python, show,
  yaml or plain, A-Z), **—** horizontal
  line, **Break** (ends the line with `\` so the next line starts on a new line; also
  Shift+Enter), **List** (bullets, numbered with nested lists counting separately, or checkboxes:
  type an `x` in the brackets to tick one), **Table** (a port table or IP plan template,
  or turn rows pasted from Excel or a CSV file into a table - a quoted CSV cell such as
  `"Preferred contact, email"` stays one cell; **Align column > Left / Center / Right**
  lines up the column the cursor is in, or every column you select - select the whole
  table to align them all; the preview shows it at once), **Quote** (a `>` quote, or a
  Note / Tip / Important / Warning / Caution box), **Link**,
  **Image** (pick a file; saved as a relative path when it's in the same folder tree as your .md),
  and **Clear** (removes bold, italic, strikethrough and `code` from the selection, or from
  the word at the cursor; in a code block it removes the block's fences and keeps the text).
  With the cursor in a code block, the **```** list changes that block's tag instead of
  starting a new block (plain takes the tag off).
  Select text first to format it, or click with nothing selected to insert a placeholder.
  Bold, Italic, Strikethrough, Quote and the lists toggle: pick again to remove them.
  Line breaks: like every Markdown reader (GitHub, VS Code...), lines with a single Enter
  between them flow together into one paragraph, and a blank line starts a new one. To
  keep a line break inside a paragraph, use **Break** or Shift+Enter (adds `\` at the
  line end); the file stays standard Markdown, so other readers show the same.
  Tip: `<word>` vanishes from the preview (Markdown reads it as an HTML tag); write
  `\<word\>` or put it in `code` to show the angle brackets.
  Ctrl+Z undoes a toolbar change, Ctrl+Y redoes it.
- **Configs open as Markdown notes, and only `.md` files are saved:** open a `.cfg`,
  `.cisco-ios`, `.txt`, `.junos`, `.sh`, `.yml`, `.json`, `.py`, `.j2` ... and you get a new
  Markdown document with the config in one code block, tagged with its language
  (` ```cisco `, ` ```junos ` ...) - just like the welcome page. Write notes above and
  below it, change the tag, add more blocks. The title bar shows where it goes
  (`switch.cfg → switch.md (not saved)`); Save offers `switch.md` in the same folder, and
  the config itself is never written to. A `.txt` could be anything, so its text decides
  the tag: a Cisco config is cisco, `set` lines junos, a `R1#show ...` paste show output;
  a `.txt` of plain notes opens as it is. The one exception is `theme.toml`
  (View > Edit theme.toml), which is saved in place, in your settings folder.
- **Terminal-style code blocks:** fenced blocks are drawn one tab in, on a near-black
  background with a title bar (the language and a Copy button), in both the editor and the
  preview, and in both the dark and light theme. Only the display is indented: the file
  stays standard Markdown that GitHub shows the same way.
  Coloured: ` ```cisco `, ` ```junos `, ` ```bash ` (`sh` / `shell`), ` ```show ` for
  command output, ` ```yaml ` (`yml`) and ` ```json ` for inventories, playbooks and
  API responses, ` ```python ` (`py`) for scripts - keywords, function names, strings
  (a `"""docstring"""` over several lines too), comments, numbers, `@decorators` - and
  ` ```jinja ` (`jinja2`, `j2`) for config templates: the Cisco config is colored as
  usual and the Jinja tags on top of it, `{{ variables }}`, `{% for %}` / `{% if %}` and
  `{# comments #}` (also over several lines). Any other language still gets the block,
  in plain text. ` ```cisco ` covers IOS, IOS-XE, NX-OS and ASA; ` ```junos ` both set
  style and brace style; ` ```bash ` (also `sh`, `shell`) keywords, commands,
  `$VARIABLES`, "strings", `--flags` and comments.
- **Right-click menu** in the editor: on a misspelled word, spelling suggestions,
  Add to dictionary and Ignore first; then Cut, Copy, Paste, Select all, and for Markdown
  Bold, Italic, Strikethrough, Inline code, Link, Line break and Clear formatting, acting
  on the selection. Right-clicking keeps your selection (the text box alone would move
  the cursor to the click). Cut can be undone with Ctrl+Z.
- **Find and replace** (Ctrl+F / Ctrl+H, or the Edit menu): a bar above the editor with
  "3 of 12" counting, every match highlighted, Match case, Replace and Replace all
  (Ctrl+Z undoes a Replace all). Text selected when you press Ctrl+F is searched for.
- **Light and dark themes:** View > Theme > Dark, Light or Follow system (remembered).
  Code blocks stay dark (terminal style) in both.
- **Color picker:** View > Colors... changes the code block colors with a color picker,
  with a live preview. Save writes them to `theme.toml`, Cancel puts the old ones back.
- **Open Recent** (File menu): the last 10 files, newest first. Hover an entry for its
  full path; files that no longer exist are dropped from the list.
- **Text size** (View > Text size, or **[-] Text 15 [+]** in the status bar, remembered):
  the size of the document text, the same in the editor and the preview - prose, code (one
  point smaller) and headings all follow it, with the same color and line spacing in both
  panes. Menus and buttons keep their size.
- **Zoom** the whole window: Ctrl + (or Ctrl =), Ctrl -, Ctrl 0 to reset, or the View menu.
  Remembered between runs, along with the window size.
- **Tables** (columns lined up left, center or right), **task lists and strikethrough**
  in the preview
- **Unsaved-changes warning** before New, Open, Open Recent, Edit theme.toml, Quit or closing the window
- **ⓘ About window** (top right): credits, version, Rust version, GitHub link,
  libraries and their licenses, keyboard shortcuts, and the MIT license
- **App icon** on the window, taskbar and the .exe
- Headings, **bold**, *italic*, bulleted and numbered lists, links, local images
- ` ```show ` blocks (also `output`) for pasted command output: the prompt and command stand
  out, interfaces and addresses are colored, and status words too: up / connected /
  established / FULL in the permit color, down / notconnect / err-disabled /
  administratively down / Idle in the deny color
- Copy button on each code block (copies just the config)
- Note / Tip / Important / Warning / Caution boxes (GitHub `> [!WARNING]` style)
- Highlight colors you can change with View > Colors... or in `theme.toml`
- Open / Save / Save As (Ctrl+O, Ctrl+S, Ctrl+Shift+S, Ctrl+N)
- Keeps each file's line endings: Windows (CRLF) files stay CRLF when saved

### Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+N / Ctrl+O | New / Open |
| Ctrl+S / Ctrl+Shift+S | Save / Save As |
| Ctrl+B / Ctrl+I | Bold / Italic |
| Ctrl+Shift+X | Strikethrough |
| Ctrl+Space | Clear formatting |
| Shift+Enter | Line break that every Markdown reader shows (`\` + new line) |
| Ctrl+Z / Ctrl+Y | Undo / Redo |
| Ctrl+1 / Ctrl+2 / Ctrl+3 | Editor only / Split / Preview only |
| Ctrl+Shift+P | Publish check |
| Ctrl+F / Ctrl+H | Find / Find and replace |
| Enter or F3 / Shift+Enter or Shift+F3 | Next / previous match |
| Esc | Close the find bar |
| Ctrl + / Ctrl - / Ctrl 0 | Zoom in / out / reset |

- `MarkdownCFG notes.md` opens a file directly (works with Windows "Open with")

### What gets colored in config blocks

| Category    | Examples                                                  |
|-------------|-----------------------------------------------------------|
| `comment`   | `! ...` (cisco), `# ...` and `/* ... */` (junos)          |
| `command`   | first word on a line: `interface`, `router`, `set`        |
| `interface` | `Gi0/1`, `GigabitEthernet1/0/24`, `Po10`, `Vlan100`, `ge-0/0/0`, `ae0` |
| `address`   | IPv4, masks, CIDR, IPv6, Cisco MACs (`0011.2233.aabb`)    |
| `permit`    | `permit`, `accept`, `enable`, and `no shutdown`           |
| `deny`      | `deny`, `reject`, `discard`, `shutdown`                   |
| `number`    | plain numbers, e.g. ACL and VLAN IDs                      |
| `keyword`   | bash: `if then fi`, `for do done`, `case esac`, `export`  |
| `variable`  | bash: `$HOST`, `${IFACE}`, `$1`, `NAME=` assignments      |
| `string`    | bash: `"double"` and `'single'` quoted text               |
| `flag`      | bash: `-c`, `--dry-run`                                   |

## What Markdown CFG writes, and where

Nothing is hidden. The app writes only these files, and only for you:

| File | Where | When | What's in it |
|---|---|---|---|
| Your notes (`.md`) | Wherever you save them | Only when you save | Your text. A config you open is never written to: saving makes a separate `.md` |
| `app.ron` | `%APPDATA%\MarkdownCFG\data\` (Linux: `~/.local/share/markdowncfg/`) | When the app closes, and every 30 seconds while it runs | Window size, zoom, text size, View choices, recent files, words you added to the spelling dictionary. RON (Rusty Object Notation) is the plain-text format eframe uses for this; you can open it in any text editor |
| `theme.toml` | Same folder as `app.ron` | Only when you save colors (View > Colors > Save, or Edit theme.toml) | Your code-block colors, with comments explaining each one |

Nothing is written next to the program, so it runs from `C:\Program Files`, a read-only
share or a USB stick. It needs no admin rights, no installer and no registry entries, and
it never connects to the internet: no updates, no telemetry. The only time anything
leaves your PC is when you click a web link, which opens your browser. The spelling
dictionary is built into the program. To remove every trace, delete the program and the
settings folder above.

### Why TOML?

**TOML** stands for **Tom's Obvious, Minimal Language**. Tom Preston-Werner, a co-founder
of GitHub, created it in 2013 as a settings format people can read and edit by hand. The
specification is open (MIT licensed) at [toml.io](https://toml.io). Markdown CFG uses it
for colors because:

- it's plain text: `name = "value"` lines grouped under `[headings]`, like an INI file
  but with exact rules
- it allows `#` comments, so the file can explain each color (JSON can't)
- it's the standard settings format in Rust: Rust's own project file, `Cargo.toml`, is TOML
- reading and writing it takes one small, widely used library (`toml`, MIT / Apache-2.0)

You never have to touch it: View > Colors does everything with a color picker. The file
is there so you can see exactly what's stored, edit it by hand if you like, and copy your
colors to another PC.

## Changing colors

**The easy way:** View > Colors... opens a color picker for every category. Changes show
in the preview straight away; **Save** writes them to `theme.toml` (your comments and
word colors are kept), **Cancel** puts the old colors back.

**By hand:** the colors file is `theme.toml` in your settings folder
(`%APPDATA%\MarkdownCFG\data\` on Windows, `~/.local/share/markdowncfg/` on Linux). It
isn't there until you need it: until then the built-in colors are used. **Save** in
View > Colors, or **Edit theme.toml**, creates it; the Colors window shows its path and
has an **Open folder** button. (Up to v1.1 it sat next to the program; a file there is
copied over once on first run, and the old one is left alone - delete it when you like.)
Code blocks look like a terminal in both themes, so one set of colors, `[code]`, is used
for both. The title bar and border shades are worked out from `background`:

```toml
[code]
background = "#0C0C0C"
text = "#D4D4D4"
comment = "#6A9955"
command = "#569CD6"
interface = "#4EC9B0"
address = "#CE9178"
permit = "#6CCB5F"
deny = "#F44747"
number = "#DCDCAA"
keyword = "#C586C0"
variable = "#9CDCFE"
string = "#CE9178"
flag = "#D7BA7D"
```

Use **View > Edit theme.toml** to open it, change a color, and save (**Ctrl+S**): the new
colors apply right away. (If you edit it in another program, use **View > Reload colors**.)
Files made by older versions are updated automatically: your colors are kept, any
new color settings are added, and the old default background (`#1E1E1E`) becomes the
darker terminal black. A `[code_light]` section from v0.5 is no longer used; you can
delete it.

**Coloring one specific word:** add a line with that word to the `[code]` section.
It overrides the category color wherever that word appears in a colored code block
(any upper/lower case; not in comments):

```toml
shutdown = "#F44747"
no = "#F44747"
```

If a value isn't a valid `#RRGGBB` color, the status bar says which setting to fix.
Any color you leave out falls back to the default.

## Building

1. Install Rust: <https://rustup.rs> (on Windows, accept the Visual Studio
   Build Tools prompt if it appears)
2. From this folder:

```
cargo run              # build and run (debug, quicker to compile)
cargo build --release  # small, optimized program: target/release/MarkdownCFG(.exe)
cargo test             # run the tests
```

The first build downloads the dependencies and takes a few minutes.
After that, builds are much faster.

**Standalone .exe (Windows):** `target\release\MarkdownCFG.exe` is the whole app, one
file of about 7 MB. Copy it anywhere and run it, no installer needed. The Microsoft C
runtime is built in (set in `.cargo/config.toml`), so it also runs on PCs without the
Visual C++ Redistributable. It never writes to its own folder, so it runs from
`C:\Program Files`, a read-only share or a USB stick just as well. Settings (zoom, theme,
recent files, added spelling words) and your colors (`theme.toml`, once you save some)
are kept per user in `%APPDATA%\MarkdownCFG\data`. Close the app before rebuilding: Windows locks a running .exe
("Access is denied").

**Windows .exe icon:** the build embeds `assets/icon.ico` using the Windows resource
compiler from the Visual Studio Build Tools. If that isn't installed, the build still
succeeds with a warning and the .exe just shows the default icon.

**Linux:** you need a desktop with OpenGL. The Open/Save dialogs use
the XDG desktop portal (`xdg-desktop-portal`), which most desktops
already have.

## License check

All dependencies must be MIT-compatible. To check:

```
cargo install cargo-deny
cargo deny check licenses
```

The allow-list is in `deny.toml`. The one non-MIT-style entry is **MPL-2.0**, for the
spell checker `spellbook`: MPL is file-level copyleft, so it only covers spellbook's own
files (used unchanged from crates.io) and doesn't reach this MIT code.

The libraries Markdown CFG uses directly (each brings a few of its own, all on the
allow-list):

| Library | What for | License |
|---|---|---|
| eframe / egui | The window and everything drawn in it | MIT or Apache-2.0 |
| egui_commonmark | Draws the Markdown in the preview | MIT or Apache-2.0 |
| pulldown-cmark | Reads Markdown inside table cells (the preview draws tables itself, so alignment shows) | MIT |
| egui_extras, image | Shows PNG / JPEG / GIF images in the preview | MIT or Apache-2.0 |
| rfd | The Open / Save dialogs | MIT |
| serde, toml | Reading and writing `theme.toml` | MIT or Apache-2.0 |
| spellbook | Spell check | MPL-2.0 |
| winresource | Build time only: puts the icon into the .exe | MIT |

The spelling dictionary (SCOWL en_US) has its own permissive license, in
[assets/dict/license](assets/dict/license).

## Project layout

```
src/main.rs       starts the window
src/app.rs        app state, menus, layouts (Editor / Split / Preview), text size
src/editor.rs     the editor pane: toolbar, text box, right-click menu (+ tests)
src/format.rs     what each toolbar button does to the text (+ tests)
src/md_style.rs   Markdown highlighting for the editor pane (+ tests)
src/preview.rs    the preview pane: terminal-style code blocks, tables with alignment (+ tests)
src/outline.rs    the Outline panel: the document's headings (+ tests)
src/spell.rs      spell check: which words are prose, misspellings, suggestions (+ tests)
assets/dict/      the en_US Hunspell dictionary (SCOWL) built into the .exe, + its license
src/highlight.rs  the cisco/junos highlighter (+ tests)
src/bash.rs       the bash highlighter (+ tests)
src/show.rs       the ```show (command output) highlighter (+ tests)
src/data.rs       the yaml / json highlighter (+ tests)
src/python.rs     the python highlighter (+ tests)
src/jinja.rs      the jinja highlighter: Cisco colors with the tags on top (+ tests)
src/publish.rs    Tools > Publish check: addresses, AS numbers, hostnames,
                  domains, SNMP info, secrets; scrubbing and the note (+ tests)
src/file_ops.rs   open/save, line endings, configs as notes (tag guessing), recent files (+ tests)
src/find.rs       find and replace: search functions (+ tests) and the find bar
src/theme.rs      theme.toml colors and the light theme's shades (+ tests)
src/colors.rs     View > Colors... window (color picker)
src/about.rs      ⓘ About window (About / Libraries / Shortcuts / License tabs)
build.rs          captures Rust + library versions for About; embeds the .exe icon
.cargo/config.toml  Windows: builds the C runtime into the .exe (standalone)
.github/workflows/build.yml  builds the Windows and Linux downloads on GitHub
assets/           app icon (icon.ico, PNGs, SVG masters; icon-256.png is also the logo in
                  the About box) and the screenshot
examples/welcome.md  shown at startup when no file is open
```

## Roadmap

### Released

| Version | What it added |
|---|---|
| **v0.1** | Split view editor + live preview, open/save, ` ```cisco ` and ` ```junos ` highlighting, editable colors |
| **v0.2** | Formatting toolbar, zoom (remembered), unsaved-changes warning, About box |
| **v0.3** | File · View · ⓘ layout, tabbed About (libraries, shortcuts, license), Markdown highlighting in the editor, Image button, app icon |
| **v0.4** | Renamed to **Markdown CFG**, ` ```bash ` / `sh` / `shell` blocks, code lines scroll instead of wrapping |
| **v0.4.1** | Title updates right after opening a file, cursor ready after File > New, file names (not full paths) in the status bar, corrected example configs |
| **v0.4.2** | Saving `theme.toml` applies colors at once, old color files upgrade themselves, color single words (e.g. `shutdown = "#F44747"`), "Welcome" title on the start page |
| **v0.4.3** | Bug fixes: "Don't save" + a cancelled Open keeps the unsaved warning, Italic no longer breaks **bold**, Ctrl+Y redoes toolbar edits, List button toggles and skips blank lines, Windows (CRLF) files open and save cleanly |
| **v0.5.0** | Find & replace (Ctrl+F / Ctrl+H), light theme with a Dark / Light / Follow system switch, color picker (View > Colors...), File > Open Recent, numbered-list button, Edit menu |
| **v0.5.1** | Softer light theme (gray "paper" tones instead of near-white), darker toolbar buttons with dark labels, darker File · Edit · View row. Older `theme.toml` files get the new light code-block background automatically |
| **v0.5.2** | Terminal-style code blocks (indented, near-black, title bar with Copy) in the editor and preview, in both themes; Strikethrough, Clear formatting, checklist, Quote and Note/Warning boxes; List dropdown; Editor / Split / Preview layouts (Ctrl+1/2/3) |
| **v0.6.0** | Publish check (Tools, Ctrl+Shift+P): public IPv4/IPv6 and secrets, with convert to documentation addresses; ` ```show ` blocks for command output with status colors; Table dropdown (port table, IP plan, Excel/CSV to table); Tools menu |
| **v0.7.0** | Outline panel (View > Outline panel): the document's headings on the left, click one to jump to it; a link to another local `.md` file opens it here instead of in the browser; `[text][ref]` links work wherever `[ref]:` is defined, even across a code block; a cisco/junos/bash block indented under a list item keeps its colours, title bar and Copy button; both panes go back to the top when a file is opened; wrapped code lines stay inside the block in the editor |
| **v0.8.0** | The preview scrolls along with the editor, and only draws the pieces on screen - about half the CPU when scrolling a 4,000-line file; images beside the document load on Windows; GitHub builds the Windows `.exe` and the Linux build for you |
| **v0.9.0** | ` ```yaml ` and ` ```json ` blocks; the publish check reads BGP AS numbers and can swap them for RFC 5398's 64496-64511, and can add a note saying what was replaced and why; heading levels you can tell apart in both panes; View > Preview follows the editor |
| **v0.9.1** | Fix: a toolbar button acts on what you selected again. Clicking Bold, a fence or **Table > From selection** took the keyboard from the editor and the selection went with it, so the action ran against an empty range - which is why turning pasted CSV rows into a table appeared to do nothing |
| **v0.9.2** | Fix: the Linux download runs on older machines again. It was built on GitHub's newest Ubuntu and wanted glibc 2.43, so it would not start on Ubuntu 24.04 or anything before it; it is now built on 22.04 (glibc 2.35). The Windows `.exe` was never affected |
| **v1.0.0** | First stable release. Config files (`.cisco-ios`, `.cfg`, `.conf`, `.junos`, `.sh`, `.yml`, `.json`, `.txt`) open as configs, line for line, instead of being read as Markdown. Publish check: hostnames and domains (everywhere they appear), SNMP location/contact and secrets are replaced with placeholders; **Scrub everything** and a "Scrubbed for publishing" note. Text size: the same in the editor and preview, adjustable (View > Text size, status bar). Right-click menu: Cut, Copy, Paste, Select all, formatting. **Break** button and Shift+Enter for line breaks every reader shows. Fixes: stray `^M` (`\r`) at line ends, a BOM hiding the first heading |
| **v1.1.0** | ` ```python ` blocks (docstrings and triple-quoted strings across lines) and ` ```jinja ` templates (Cisco colors with the `{{ }}`, `{% %}` and `{# #}` tags on top); `.py` and `.j2` / `.jinja` files open as code, and a publish note in a template is a `{# #}` comment so it never ends up in a rendered config. The publish check also finds `password = "..."` and `api_token: ...` in code. The ` ``` ` list is A-Z, and the welcome page shows every block type. View > Preview follows the editor is now off by default, for smoother scrolling |
| **v1.2.0** | A Markdown editor first: a config, script or `.txt` opens as a new Markdown note, the config in a code block tagged with its language (guessed from the extension, or from the text for a `.txt`), so you can write notes around it and change the tag in the editor. Save writes a separate `.md` next to it - the config file is never changed ("config mode" from v1.0 is gone, so is the comment-style publish note). The preview is display only. A selection stays highlighted while a toolbar menu is open. With the cursor in a code block, the ``` list changes its tag and Clear removes its fences. Spell check in the editor (right-click for suggestions, Add to dictionary, Ignore) and a document map on the editor's right edge. `theme.toml` moved to your settings folder and is only made when you save colors, so the app never writes next to the .exe |
| **v1.3.0** | Table > Align column > Left / Center / Right: lines up the column the cursor is in, or every column you select (select the whole table to align them all). The preview now draws tables itself, so the alignment shows at once - egui_commonmark ignores it. Table > From selection keeps a quoted CSV cell with a comma in it (`"Preferred contact, email"`) as one cell. The About box shows the app's logo, and its Libraries tab lists spellbook. README: what the app writes and where, why TOML, and every dependency with its license |

### Planned

**Next:** nothing scheduled yet.

**Ideas:**
- Smart paste: a pasted config or `show` output lands in a code block already tagged
- ` ```diff ` blocks: `+` lines green, `-` lines red, for `show | compare` /
  `show archive config differences` output
- Change-plan templates: Purpose, Pre-checks, Change, Verification, Rollback
- Remember where you were in each file
- Code signing, so Windows stops warning about an unknown publisher

**Not planned, but measured:** faster editing in a long file. Every keystroke lays the
whole document out again: about 27 ms on a 4,000-line file. Almost none of that is this
app's own work - with the font held the same, a file with no Markdown at all costs about
as much as one with 480 code blocks (1.00s against 1.07s for 40 keystrokes), so the
Markdown styling is roughly 7% of it. The rest is egui laying out every line, on screen
or not, so the fix is for the editor to lay out only the lines you can see - which
egui's text box doesn't do.

> **Tip for very long files:** View > Monospace editor font is cheaper than the
> proportional one - 1.00s against 1.17s for the same 40 keystrokes - because
> proportional text takes more work to shape.

**Known limitation:** the preview draws the document in pieces - the Markdown between
them, each code block, and each table - so text that carries on in a list item *after* a
code block comes out at the left margin instead of under the bullet, and so does a list
nested after one. Markdown has no way to say "carry on with the previous item", so this
needs a code-block hook in egui_commonmark, which 0.26 doesn't have.

## Note on example addresses

IPv4 addresses in the examples and tests are private RFC 1918 ranges
(10/8, 172.16/12, 192.168/16).

> **Note:** All IPv6 addresses in this project use the documentation prefix `2001:db8::/32` (RFC 3849). They are examples only. Replace them with your own addressing.

## Credits
* **Concept, Design & Testing:** Ron Staples
* **Built With:** Claude AI
* **Spell check:** [spellbook](https://github.com/helix-editor/spellbook) (MPL-2.0) with the
  en_US Hunspell dictionary from [SCOWL](http://wordlist.aspell.net/) via
  [wooorm/dictionaries](https://github.com/wooorm/dictionaries) - see
  [assets/dict/license](assets/dict/license)


## License
[MIT](LICENSE) — free to use, modify and distribute, with attribution and no
warranty.
