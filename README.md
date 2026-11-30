# Markdown CFG

Concept and design by Ron Staples · Vibe programming by Claude AI · First draft: Sunday, November 29, 2026

A lightweight Markdown reader/editor for network engineers.
Editor on the left, live preview on the right, with syntax highlighting
for Cisco, Junos and Bash.

![Markdown CFG: editor on the left, live preview on the right](assets/Screenshot.png)

Written in Rust with [egui](https://github.com/emilk/egui). Runs on Windows
and Linux (macOS should work but isn't tested). MIT licensed.

## Features (v0.4)

- Split view: edit Markdown on the left, live preview on the right (drag the divider;
  each side keeps at least 25% of the window)
- **Editor highlights Markdown as you type:** larger headings, dimmed `**` / `#` markers,
  colored links and list bullets, and cisco/junos blocks in their config colors.
  View > Monospace editor font switches all text to monospace (remembered).
- **Formatting toolbar:** **B**old, *I*talic, `<>` inline code, **Aa** heading sizes,
  **```** code fence (cisco / junos / plain), **—** horizontal line, **• List**, **Link**,
  **Image** (pick a file; saved as a relative path when it's in the same folder tree as your .md).
  Select text first to format it, or click with nothing selected to insert a placeholder.
  Ctrl+Z undoes a toolbar change.
- **Zoom** the whole window: Ctrl + (or Ctrl =), Ctrl -, Ctrl 0 to reset, or the View menu.
  Remembered between runs, along with the window size.
- **Unsaved-changes warning** before New, Open, Edit colors, Quit or closing the window
- **ⓘ About window** (top right): credits, version, Rust version, GitHub link,
  libraries and their licenses, keyboard shortcuts, and the MIT license
- **App icon** on the window, taskbar and the .exe
- Headings, **bold**, *italic*, bulleted and numbered lists, links, local images
- ` ```cisco ` blocks: IOS, IOS-XE, NX-OS and ASA
- ` ```junos ` blocks: set style and brace style
- ` ```bash ` blocks (also `sh`, `shell`): keywords, commands, `$VARIABLES`, "strings", `--flags`, comments
- Copy button on each config block (copies just the config)
- Highlight colors you can edit in `theme.toml`
- Open / Save / Save As (Ctrl+O, Ctrl+S, Ctrl+Shift+S, Ctrl+N)

### Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+N / Ctrl+O | New / Open |
| Ctrl+S / Ctrl+Shift+S | Save / Save As |
| Ctrl+B / Ctrl+I | Bold / Italic |
| Ctrl+Z / Ctrl+Y | Undo / Redo |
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

## Changing colors

On first run Markdown CFG creates `theme.toml` next to the program:

```toml
[code]
background = "#1E1E1E"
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

Use **View > Edit colors** to open it, change a color, and save (**Ctrl+S**): the new
colors apply right away. (If you edit it in another program, use **View > Reload colors**.)
Files made by older versions are updated automatically: your colors are kept and any
new color settings are added.

**Coloring one specific word:** add a line with that word to the `[code]` section.
It overrides the category color wherever that word appears in cisco, junos and bash
blocks (any upper/lower case):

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

The allow-list is in `deny.toml`.

## Project layout

```
src/main.rs       starts the window
src/app.rs        app state, menus, split layout
src/editor.rs     left pane (toolbar + text editor)
src/format.rs     what each toolbar button does to the text (+ tests)
src/about.rs      ⓘ About window (About / Libraries / Shortcuts / License tabs)
src/md_style.rs   Markdown highlighting for the editor pane (+ tests)
build.rs          captures Rust + library versions for About; embeds the .exe icon
assets/           app icon (icon.ico, PNGs, SVG masters)
src/preview.rs    right pane; splits out cisco/junos blocks
src/highlight.rs  the cisco/junos highlighter (+ tests)
src/bash.rs       the bash highlighter (+ tests)
src/theme.rs      loads theme.toml colors (+ tests)
src/file_ops.rs   open/save dialogs
examples/welcome.md  shown at startup when no file is open
```

## Roadmap

- **v0.2 (done):** toolbar, zoom, unsaved-changes warning, About
- **v0.3 (done):** File · View · ⓘ layout, tabbed About, editor highlighting, Image button, app icon
- **v0.4 (done):** renamed to Markdown CFG, ` ```bash ` blocks
- **v0.4.1 (done):** window title updates right after opening a file; File > New puts
  the cursor in the editor with a hint; status bar shows file names, not full paths
  (hover it for the full path); corrected welcome-page examples
- **v0.4.2 (done):** saving theme.toml applies colors immediately; old theme.toml files
  are upgraded automatically; the start page is titled "Welcome"; color single words
  (e.g. `shutdown = "#F44747"`)
- **Next:** Python blocks (if wanted), recent files, light/dark themes, color picker screen
- **v0.3:** tables, task lists, more code languages, highlighting in the editor pane
- **v0.4:** click links between local `.md` files, outline panel, find & replace
- **Later:** "publish check" for public IPs, `show` output blocks, export to HTML

## Note on example addresses

IPv4 addresses in the examples and tests are private RFC 1918 ranges
(10/8, 172.16/12, 192.168/16).

> **Note:** All IPv6 addresses in this project use the documentation prefix `2001:db8::/32` (RFC 3849). They are examples only. Replace them with your own addressing.

## Author
Concept and design by **Ron Staples**. Vibe programming by Claude AI.

## License
[MIT](LICENSE) — free to use, modify and distribute, with attribution and no
warranty.
