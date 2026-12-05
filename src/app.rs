//! The app itself: what it remembers (state) and how the window is laid out.
//!
//! egui is "immediate mode": `ui` runs every frame (many times a
//! second) and simply describes the whole window from the current state.
//! No callbacks to wire up - if a button was clicked, `clicked()` is
//! true on that frame and we act on it right there.

use crate::colors::{ColorsAction, ColorsWindow};
use crate::find::{self, FindAction, FindBar};
use crate::publish::{self, PublishAction, PublishWindow};
use crate::{about, editor, editor::Action, file_ops, outline, preview, spell, theme::Theme};
use eframe::egui::{self, ThemePreference};
use egui_commonmark::CommonMarkCache;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Shown when the app starts with no file, so you can see what it does.
/// (Addresses are RFC 1918 private and 2001:db8::/32 documentation ranges.)
/// The welcome page is built into the program from examples/welcome.md.
/// On Windows, git usually checks that file out with "\r\n" line endings,
/// so it's cleaned to plain "\n" once, the first time it's used (LazyLock).
static WELCOME: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| file_ops::normalize_newlines(include_str!("../examples/welcome.md").to_string()));

/// Something that would throw away the current text. If there are
/// unsaved changes we park it here and ask first.
enum Pending {
    New,
    Open,
    OpenPath(PathBuf),
    Quit,
}

/// Everything the app remembers between frames.
pub struct MdReader {
    ctx: egui::Context,        // handle to egui (cheap to keep around)
    text: String,              // the Markdown being edited
    path: Option<PathBuf>,     // the file it came from (None = not saved yet)
    dirty: bool,               // unsaved changes?
    crlf: bool,                // file had Windows \r\n line endings (kept on save)
    /// A config, script or text file opened as a new Markdown note: the
    /// file it came from. It is never written to; the note is saved as a
    /// separate .md (`path` stays None until it is).
    source: Option<PathBuf>,
    theme: Theme,              // highlight colors from theme.toml
    theme_pref: ThemePreference, // View > Theme: Dark, Light or Follow system
    layout: Layout,            // Editor only, Split, or Preview only
    cache: CommonMarkCache,    // the Markdown renderer's scratch space
    status: String,            // message in the bottom bar
    pending: Option<Pending>,  // waiting on "Save changes?" answer
    allow_close: bool,         // true once it's OK to close the window
    about: about::AboutWindow, // the About window (opened with the ⓘ button)
    colors: ColorsWindow,      // View > Colors... (color picker)
    publish: PublishWindow,    // Tools > Publish check
    look: editor::EditorLook,  // the editor's Markdown coloring (cached)
    mono: bool,                // View > Monospace editor font
    text_size: f32,            // View > Text size: editor and preview, in points
    outline: bool,             // View > Outline panel (headings on the left)
    doc_map: bool,             // View > Document map (zoomed-out strip, editor's right edge)
    spell_on: bool,            // View > Spell check
    spell: spell::Spell,       // the checker, with your added words
    recent: Vec<PathBuf>,      // File > Open Recent, newest first
    // Undo for toolbar edits: (text before, text after) for each edit.
    // egui's own undo handles typing; this handles button changes
    // (and Replace / Replace all).
    format_undo: Vec<(String, String)>,
    // Redo for toolbar edits: undone (before, after) pairs, newest last.
    format_redo: Vec<(String, String)>,
    find: FindBar,             // the Find / Replace bar above the editor
    marks: editor::Marks,      // search matches, and which one is selected
    scroll_to: Option<Range<usize>>, // scroll the editor to this match (once)
    // Put each pane back at the top (a file was just opened). One flag per
    // pane, because in Editor only or Preview only just one of them draws.
    scroll_top_editor: bool,
    scroll_top_preview: bool,
    /// Which byte of the text is at the top of the editor, and whether it
    /// moved this frame - that's when the preview follows along.
    editor_top: usize,
    follow_preview: bool,
    /// The selection the editor had while it still had the keyboard, so a
    /// toolbar button knows what you had picked out.
    last_selection: Option<egui::text_selection::CCursorRange>,
    /// View > Preview follows the editor. Off leaves the two panes to be
    /// scrolled on their own. Off by default (v1.1): scrolling is smoother
    /// without it. Your choice is saved.
    sync_scroll: bool,
    /// Where each piece of the document ended up in the preview last frame.
    preview_state: preview::PreviewState,
    last_title: String,        // so we only update the title when it changes
    refocus: u8,               // frames left to pull focus back to the editor
    refocus_selection: Option<egui::text_selection::CCursorRange>, // ...with this selection
}

impl MdReader {
    pub fn new(cc: &eframe::CreationContext<'_>, file: Option<PathBuf>) -> Self {
        // Teach egui how to load images (png/jpeg/gif from disk).
        egui_extras::install_image_loaders(&cc.egui_ctx);

        // Load the spelling dictionary on another thread, so the window
        // doesn't wait for it; redraw once it's in to show the underlines.
        let ctx = cc.egui_ctx.clone();
        spell::load_in_background(move || ctx.request_repaint());

        // Solid scroll bars that take their own space, instead of egui's
        // default thin ones that float over the text and fade out.
        // (all_styles_mut: for both the dark and the light theme.)
        cc.egui_ctx.all_styles_mut(|style| style.spacing.scroll = egui::style::ScrollStyle::solid());

        // Light theme: soft grays instead of egui's near-white (easier on the eyes).
        cc.egui_ctx.set_visuals_of(egui::Theme::Light, crate::theme::soft_light_visuals());

        // Restore the zoom level from last time, if there is one.
        // and_then: "if there is storage, try to read 'zoom' from it".
        if let Some(zoom) = cc.storage.and_then(|s| eframe::get_value::<f32>(s, "zoom")) {
            cc.egui_ctx.set_zoom_factor(zoom);
        }

        // Dark, Light or Follow system - dark unless you picked another one.
        let theme_pref = cc
            .storage
            .and_then(|s| eframe::get_value::<String>(s, "theme"))
            .map_or(ThemePreference::Dark, |name| pref_from_name(&name));
        cc.egui_ctx.set_theme(theme_pref);
        heading_sizes(&cc.egui_ctx);

        let (theme, status) = Theme::load();
        let mut app = MdReader {
            ctx: cc.egui_ctx.clone(),
            text: WELCOME.clone(),
            path: None,
            dirty: false,
            crlf: false,
            source: None,
            theme,
            theme_pref,
            layout: cc
                .storage
                .and_then(|s| eframe::get_value::<String>(s, "layout"))
                .map_or(Layout::Split, |name| Layout::from_name(&name)),
            cache: CommonMarkCache::default(),
            status,
            pending: None,
            allow_close: false,
            about: about::AboutWindow::default(),
            colors: ColorsWindow::default(),
            publish: PublishWindow::default(),
            look: editor::EditorLook::default(),
            mono: cc.storage.and_then(|s| eframe::get_value(s, "mono")).unwrap_or(false),
            text_size: cc
                .storage
                .and_then(|s| eframe::get_value::<f32>(s, "text_size"))
                .map_or(editor::DEFAULT_TEXT_SIZE, |size| size.clamp(*editor::TEXT_SIZES.start(), *editor::TEXT_SIZES.end())),
            outline: cc.storage.and_then(|s| eframe::get_value(s, "outline")).unwrap_or(false),
            doc_map: cc.storage.and_then(|s| eframe::get_value(s, "doc_map")).unwrap_or(true),
            spell_on: cc.storage.and_then(|s| eframe::get_value(s, "spell_check")).unwrap_or(true),
            spell: spell::Spell::new(cc.storage.and_then(|s| eframe::get_value(s, "spell_words")).unwrap_or_default()),
            recent: cc.storage.and_then(|s| eframe::get_value(s, "recent")).unwrap_or_default(),
            format_undo: Vec::new(),
            format_redo: Vec::new(),
            find: FindBar::default(),
            marks: editor::Marks::default(),
            scroll_to: None,
            scroll_top_editor: false,
            scroll_top_preview: false,
            editor_top: 0,
            follow_preview: false,
            last_selection: None,
            sync_scroll: cc.storage.and_then(|s| eframe::get_value(s, "sync_scroll")).unwrap_or(false),
            preview_state: preview::PreviewState::default(),
            last_title: String::new(),
            refocus: 0,
            refocus_selection: None,
        };
        if let Some(path) = file {
            app.open_path(path);
        }
        app
    }

    // ----- actions that might lose work --------------------------------

    /// Run `action` now if there's nothing to lose, otherwise ask first.
    fn request(&mut self, action: Pending) {
        if self.dirty {
            self.pending = Some(action);
        } else {
            self.perform(action);
        }
    }

    fn perform(&mut self, action: Pending) {
        match action {
            Pending::New => self.new_file(),
            Pending::Open => {
                if let Some(path) = file_ops::pick_open() {
                    self.open_path(path);
                }
            }
            Pending::OpenPath(path) => self.open_path(path),
            Pending::Quit => {
                self.allow_close = true;
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    // ----- file actions ------------------------------------------------

    fn new_file(&mut self) {
        self.text.clear();
        self.path = None;
        self.crlf = false; // new files use plain \n (every editor reads it)
        self.source = None;
        self.dirty = false;
        self.status = "New file".into();
        self.format_undo.clear();
        self.format_redo.clear();
        editor::reset(&self.ctx);
        self.focus_editor_at_top();
    }

    fn open_path(&mut self, path: PathBuf) {
        match file_ops::read(&path) {
            // `(text, crlf)` unpacks the pair read() returns.
            Ok((text, crlf)) => {
                self.crlf = crlf;
                self.remember(&path);
                // A Markdown file (or the colors file) is edited as it is.
                // Anything else - a .cfg, .txt, .sh ... - becomes a new
                // Markdown note, the config in a code block tagged with its
                // language; the file itself is never written to.
                if file_ops::is_markdown(&path) || self.is_theme(&path) {
                    self.text = text;
                    self.status = format!("Opened {}", file_ops::name(&path));
                    self.source = None;
                    self.path = Some(path);
                } else {
                    self.text = file_ops::as_note(&path, &text);
                    self.status = format!(
                        "Opened {} as a new Markdown note - saving makes {}, the original is not changed",
                        file_ops::name(&path),
                        file_ops::name(&file_ops::note_path(&path))
                    );
                    self.source = Some(path);
                    self.path = None;
                }
                self.dirty = false;
                self.format_undo.clear();
                self.format_redo.clear();
                editor::reset(&self.ctx); // don't let Ctrl+Z undo into the old file
                self.focus_editor_at_top();
            }
            Err(e) => {
                self.status = e;
                // A recent file that was moved or deleted: drop it from the list.
                if !path.exists() {
                    self.recent.retain(|p| !file_ops::same_path(p, &path));
                    self.status = format!("{} no longer exists (removed from Open Recent)", file_ops::name(&path));
                }
            }
        }
    }

    /// Follow a link the preview was clicked on.
    ///
    /// egui collects "open this url" as a command at the end of the frame,
    /// which the integration would hand to the web browser. A link to
    /// another Markdown file on this computer is ours: take that command
    /// out of the list and open the file instead. Everything else - http,
    /// mailto, a heading anchor - is left in, so it still works as before.
    fn follow_links(&mut self, ctx: &egui::Context) {
        let doc = self.doc_path();
        let mut open = None;
        let mut unsaved = false;
        ctx.output_mut(|out| {
            out.commands.retain(|command| {
                let egui::OutputCommand::OpenUrl(url) = command else {
                    return true; // not a link: leave it alone
                };
                match file_ops::link_target(&url.url, doc.as_deref()) {
                    file_ops::Target::File(path) => {
                        open = Some(path);
                        false // handled here, don't open a browser
                    }
                    file_ops::Target::NoFolder => {
                        unsaved = true;
                        false
                    }
                    file_ops::Target::Elsewhere => true,
                }
            });
        });

        match open {
            // Same guard as File > Open Recent: offer to save first.
            Some(path) if path.exists() => self.request(Pending::OpenPath(path)),
            Some(path) => {
                self.status = format!("{} is not there", file_ops::name(&path));
            }
            None if unsaved => {
                self.status = "Save this file first, so links can tell which folder they start from".into();
            }
            None => {}
        }
    }

    /// Is this the colors file (theme.toml)? It's the one non-Markdown file
    /// edited and saved as it is.
    fn is_theme(&self, path: &Path) -> bool {
        Theme::path().is_some_and(|t| file_ops::same_path(&t, path))
    }

    /// Where the document lives, for relative links and images: the saved
    /// .md, or the file a note was made from (it will be saved next to it).
    fn doc_path(&self) -> Option<PathBuf> {
        self.path.clone().or_else(|| self.source.clone())
    }

    /// Add a file to File > Open Recent (but not the colors file).
    fn remember(&mut self, path: &Path) {
        if !self.is_theme(path) {
            file_ops::add_recent(&mut self.recent, path);
        }
    }

    /// Put the keyboard in the editor with the cursor at the top, and redraw
    /// straight away (after a file dialog closes, egui would otherwise wait
    /// for the next mouse move before showing the change).
    fn focus_editor_at_top(&mut self) {
        let top = egui::text::CCursor::new(0);
        self.refocus_selection = Some(egui::text_selection::CCursorRange::one(top));
        self.refocus = 2;
        // The cursor alone doesn't move either view.
        self.scroll_top_editor = true;
        self.scroll_top_preview = true;
        self.ctx.request_repaint();
    }

    fn save(&mut self) {
        // `.clone()` makes our own copy of the path, because save_to
        // needs to borrow `self` mutably at the same time.
        match self.path.clone() {
            Some(path) => self.save_to(path),
            None => self.save_as(),
        }
    }

    fn save_as(&mut self) {
        // A note made from a config: offer <name>.md next to it, and say
        // plainly that the config itself stays as it is.
        let (start, title) = match (&self.path, &self.source) {
            (None, Some(source)) => (
                Some(file_ops::note_path(source)),
                Some(format!("Save as Markdown - {} is not changed", file_ops::name(source))),
            ),
            (path, _) => (path.clone(), None),
        };
        if let Some(path) = file_ops::pick_save(start.as_deref(), title.as_deref()) {
            self.save_to(path);
        }
    }

    fn save_to(&mut self, path: PathBuf) {
        // Only Markdown is written: a config is never overwritten with a
        // note. (A name typed without an extension gets .md.)
        let path = if path.extension().is_none() { path.with_extension("md") } else { path };
        if !file_ops::is_markdown(&path) && !self.is_theme(&path) {
            self.status = format!(
                "Not saved: Markdown CFG only saves .md files - {} would be overwritten. Pick a name ending in .md",
                file_ops::name(&path)
            );
            return;
        }
        match file_ops::write(&path, &self.text, self.crlf) {
            Ok(()) => {
                self.status = format!("Saved {}", file_ops::name(&path));
                // Saving the colors file applies the new colors right away.
                if Theme::path().as_deref() == Some(path.as_path()) {
                    self.reload_colors();
                    self.status = "Saved theme.toml - colors applied".into();
                }
                self.remember(&path);
                if let Some(source) = self.source.take() {
                    self.status = format!("Saved {} - {} was not changed", file_ops::name(&path), file_ops::name(&source));
                }
                self.path = Some(path);
                self.dirty = false;
            }
            Err(e) => self.status = e,
        }
    }

    fn reload_colors(&mut self) {
        let (mut theme, status) = Theme::load();
        theme.dark = self.theme.dark; // keep the current light/dark choice
        self.theme = theme;
        self.look.clear();
        self.status = status;
    }

    fn edit_colors(&mut self) {
        let Some(path) = Theme::path() else {
            self.status = "Couldn't find your settings folder".into();
            return;
        };
        // No colors saved yet: write the file first (the current colors,
        // with the comments that explain each one), so there's something
        // to edit.
        if !path.exists()
            && let Err(e) = self.theme.save_colors()
        {
            self.status = e;
            return;
        }
        self.request(Pending::OpenPath(path));
    }

    /// Show the folder theme.toml is in, in Explorer (or the Linux file manager).
    fn open_theme_folder(&mut self) {
        let Some(dir) = Theme::path().and_then(|p| p.parent().map(Path::to_path_buf)) else {
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = format!("Couldn't make {}: {e}", dir.display());
            return;
        }
        let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
        if let Err(e) = std::process::Command::new(opener).arg(&dir).spawn() {
            self.status = format!("Couldn't open {}: {e}", dir.display());
        }
    }

    /// What the Colors window asked for.
    fn colors_action(&mut self, action: ColorsAction) {
        self.look.clear(); // the editor's config colors may have changed
        match action {
            ColorsAction::Changed | ColorsAction::Cancel => {}
            ColorsAction::EditFile => self.edit_colors(),
            ColorsAction::OpenFolder => self.open_theme_folder(),
            ColorsAction::Save => match self.theme.save_colors() {
                Ok(()) => {
                    self.status = "Colors saved to theme.toml".into();
                    // theme.toml open in the editor: show the new file, unless
                    // it has unsaved edits (then saving it would undo the picker).
                    let theme_path = Theme::path();
                    let showing_theme = self.path.is_some() && self.path == theme_path;
                    if let (true, Some(path)) = (showing_theme, theme_path) {
                        if self.dirty {
                            self.status = "Colors saved. theme.toml is open with unsaved edits: \
                                           saving it will overwrite the new colors"
                                .into();
                        } else {
                            self.open_path(path);
                            self.status = "Colors saved to theme.toml".into();
                        }
                    }
                }
                Err(e) => self.status = e,
            },
        }
    }

    fn format(&mut self, action: Action) {
        // Image: ask which file first, then insert it like any other edit.
        let action = match action {
            Action::PickImage => {
                let Some(image) = file_ops::pick_image(self.doc_path().as_deref()) else {
                    return; // cancelled
                };
                Action::Image(file_ops::image_link(&image, self.doc_path().as_deref()))
            }
            other => other,
        };
        let to_table = matches!(action, Action::TableFromSelection);
        let align = matches!(action, Action::AlignColumn(_));
        let before = self.text.clone();
        self.refocus_selection = Some(editor::apply(&self.ctx, &mut self.text, action, self.last_selection));
        if to_table && self.text == before {
            self.status = "Table from selection: select rows copied from Excel (tabs) or a CSV file (commas) first".into();
        }
        if align && self.text == before {
            self.status = "Align column: put the cursor in a table column first (or it already lines up that way)".into();
        }
        // Ask for editor focus over the next 2 frames: a menu that just
        // closed can grab focus back for one frame.
        self.refocus = 2;
        self.record_edit(before);
    }

    /// After a toolbar edit or a Replace: remember it for Ctrl+Z / Ctrl+Y.
    fn record_edit(&mut self, before: String) {
        if self.text != before {
            self.format_undo.push((before, self.text.clone()));
            // A new edit starts a new history branch: old redos no longer apply.
            self.format_redo.clear();
            self.dirty = true;
        }
    }

    /// Ctrl+Z right after a toolbar edit (nothing typed since): put the
    /// text back the way it was. Returns false if it wasn't ours to undo,
    /// so egui's normal undo handles it instead.
    fn undo_format(&mut self) -> bool {
        // Only undo if the text is still exactly what the last toolbar
        // edit produced (i.e. nothing typed since).
        let is_ours = matches!(self.format_undo.last(), Some((_, after)) if *after == self.text);
        if !is_ours {
            return false;
        }
        let (before, after) = self.format_undo.pop().unwrap_or_default();
        self.text = before.clone();
        // Keep it so Ctrl+Y can put the toolbar edit back.
        self.format_redo.push((before, after));
        self.dirty = true;
        editor::reset(&self.ctx);
        true
    }

    /// Ctrl+Y (or Ctrl+Shift+Z) right after undoing a toolbar edit: redo it.
    /// Returns false if there's nothing of ours to redo (e.g. you typed
    /// since), so egui's normal redo handles the key instead.
    fn redo_format(&mut self) -> bool {
        // Same check as undo: only if the text is exactly what the undo left.
        let is_ours = matches!(self.format_redo.last(), Some((before, _)) if *before == self.text);
        if !is_ours {
            return false;
        }
        let (before, after) = self.format_redo.pop().unwrap_or_default();
        self.text = after.clone();
        // Back on the undo list, so Ctrl+Z can undo it again.
        self.format_undo.push((before, after));
        self.dirty = true;
        editor::reset(&self.ctx);
        true
    }

    // ----- find and replace --------------------------------------------

    /// Ctrl+F (`replace` false) or Ctrl+H (true): open the find bar,
    /// searching for the selected text if there is some.
    fn open_find(&mut self, replace: bool) {
        // The find bar sits above the editor: bring the editor back first.
        if self.layout == Layout::Preview {
            self.set_layout(Layout::Split);
        }
        let selected = editor::selected_text(&self.ctx, &self.text);
        self.find.open(replace, selected);
        self.update_matches();
        self.marks.current = find::first_from(&self.marks.ranges, editor::cursor_byte(&self.ctx, &self.text));
        self.go_to_match();
    }

    /// Search the text again (it may have changed since last frame).
    fn update_matches(&mut self) {
        self.marks.ranges = if self.find.open {
            find::find_all(&self.text, &self.find.query, self.find.match_case)
        } else {
            Vec::new()
        };
        // Keep the selected match valid if matches disappeared.
        let count = self.marks.ranges.len();
        self.marks.current = match self.marks.current {
            _ if count == 0 => None,
            Some(i) => Some(i.min(count - 1)),
            None => None,
        };
    }

    /// Select the current match in the editor and scroll to it.
    fn go_to_match(&mut self) {
        if let Some(range) = self.marks.current.and_then(|i| self.marks.ranges.get(i)).cloned() {
            self.refocus_selection = Some(editor::select(&self.ctx, &self.text, range.clone()));
            self.scroll_to = Some(range);
        }
    }

    fn find_action(&mut self, action: FindAction) {
        let count = self.marks.ranges.len();
        match action {
            FindAction::QueryChanged => {
                // Start from where the cursor is, not the top of the file.
                self.update_matches();
                let cursor = editor::cursor_byte(&self.ctx, &self.text);
                self.marks.current = find::first_from(&self.marks.ranges, cursor);
                self.go_to_match();
            }
            FindAction::Next | FindAction::Prev if count > 0 => {
                let forward = matches!(action, FindAction::Next);
                self.marks.current = Some(match self.marks.current {
                    // Wrap around at the ends.
                    Some(i) if forward => (i + 1) % count,
                    Some(i) => (i + count - 1) % count,
                    None => 0,
                });
                self.go_to_match();
            }
            FindAction::Next | FindAction::Prev => {} // nothing found
            FindAction::Replace => {
                let Some(range) = self.marks.current.and_then(|i| self.marks.ranges.get(i)).cloned() else {
                    return;
                };
                let before = self.text.clone();
                self.text.replace_range(range.clone(), &self.find.replace);
                self.record_edit(before);
                // Carry on with the next match after the replaced text.
                self.update_matches();
                let after = range.start + self.find.replace.len();
                self.marks.current = find::first_from(&self.marks.ranges, after);
                self.go_to_match();
            }
            FindAction::ReplaceAll => {
                let (text, n) = find::replace_all(&self.text, &self.find.query, &self.find.replace, self.find.match_case);
                let before = std::mem::replace(&mut self.text, text);
                self.record_edit(before);
                self.status = format!("Replaced {n} (Ctrl+Z undoes it)");
                self.update_matches();
                self.marks.current = None;
            }
            FindAction::Close => {
                self.find.open = false;
                self.update_matches(); // clears the highlights
                // Back to the editor, with the last match still selected.
                self.refocus = 2;
            }
        }
    }

    // ----- window bits -------------------------------------------------

    fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "untitled".into())
    }

    /// Window title: "notes.md * - Markdown CFG" (the * means unsaved).
    /// The welcome page, untouched, is titled "Welcome".
    fn title(&self) -> String {
        if self.path.is_none() && !self.dirty && self.text == *WELCOME {
            return "Welcome - Markdown CFG".into();
        }
        let star = if self.dirty { " *" } else { "" };
        // A note from a config, not saved yet: what it is and where it goes.
        if let (None, Some(source)) = (&self.path, &self.source) {
            let note = file_ops::note_path(source);
            return format!("{} \u{2192} {} (not saved){star} - Markdown CFG", file_ops::name(source), file_ops::name(&note));
        }
        format!("{}{star} - Markdown CFG", self.file_name())
    }

    /// Keyboard shortcuts. (Zoom with Ctrl +, Ctrl -, Ctrl 0 is built into egui.)
    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let ctrl = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        let pressed = |s: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&s));

        // Check Save As before Save, since Ctrl+Shift+S also contains Ctrl+S.
        if pressed(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::S)) {
            self.save_as();
        } else if pressed(ctrl(Key::S)) {
            self.save();
        }
        if pressed(ctrl(Key::O)) {
            self.request(Pending::Open);
        }
        if pressed(ctrl(Key::N)) {
            self.request(Pending::New);
        }
        if pressed(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::P)) {
            self.publish.open = true;
        }
        // Ctrl+1 / 2 / 3: Editor only, Split, Preview only.
        for (key, layout) in [(Key::Num1, Layout::Editor), (Key::Num2, Layout::Split), (Key::Num3, Layout::Preview)] {
            if pressed(ctrl(key)) {
                self.set_layout(layout);
            }
        }

        // Shortcuts that change the text only work when you can see the
        // editor - in Preview only they'd change text you can't see.
        let can_edit = self.layout != Layout::Preview;
        if can_edit && pressed(ctrl(Key::B)) {
            self.format(Action::Bold);
        }
        if can_edit && pressed(ctrl(Key::I)) {
            self.format(Action::Italic);
        }
        // (Ctrl+Shift+X isn't Cut: egui only cuts on Ctrl+X with no Shift.)
        if can_edit && pressed(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::X)) {
            self.format(Action::Strike);
        }
        if can_edit && pressed(ctrl(Key::Space)) {
            self.format(Action::ClearFormat);
        }
        // Shift+Enter in the editor: a line break ("\" + new line) that every
        // Markdown reader shows, where plain Enter lines flow together.
        if can_edit && editor::has_focus(ctx) && pressed(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)) {
            self.format(Action::BreakHere);
        }
        if pressed(ctrl(Key::F)) {
            self.open_find(false);
        }
        if pressed(ctrl(Key::H)) {
            self.open_find(true);
        }
        // F3 / Shift+F3: next / previous match, while the find bar is open.
        if self.find.open {
            if pressed(KeyboardShortcut::new(Modifiers::SHIFT, Key::F3)) {
                self.find_action(FindAction::Prev);
            } else if pressed(KeyboardShortcut::new(Modifiers::NONE, Key::F3)) {
                self.find_action(FindAction::Next);
            }
        }

        // Ctrl+Z: only grab it if it's undoing a toolbar edit; otherwise
        // leave the key press alone so the editor's own undo gets it.
        let ctrl_z = ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(Key::Z));
        if can_edit && ctrl_z && self.undo_format() {
            ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        }

        // Ctrl+Y or Ctrl+Shift+Z: same idea for redo.
        let ctrl_y = ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(Key::Y));
        let ctrl_shift_z = ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(Key::Z));
        if can_edit && (ctrl_y || ctrl_shift_z) && self.redo_format() {
            ctx.input_mut(|i| {
                i.consume_key(Modifiers::COMMAND, Key::Y);
                i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            });
        }
    }

    /// The "Save changes?" box, shown while an action is waiting.
    fn unsaved_prompt(&mut self, ctx: &egui::Context) {
        if self.pending.is_none() {
            return;
        }
        let mut choice = None; // "save", "discard" or "cancel"
        let modal = egui::Modal::new(egui::Id::unique("unsaved")).show(ctx, |ui| {
            ui.heading("Unsaved changes");
            ui.label(format!("Save changes to {} first?", self.file_name()));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = Some("save");
                }
                if ui.button("Don't save").clicked() {
                    choice = Some("discard");
                }
                if ui.button("Cancel").clicked() {
                    choice = Some("cancel");
                }
            });
        });
        if modal.should_close() && choice.is_none() {
            choice = Some("cancel"); // Escape or click outside = Cancel
        }

        match choice {
            Some("save") => {
                self.save();
                // Only carry on if the save worked (not cancelled/failed).
                if !self.dirty {
                    if let Some(action) = self.pending.take() {
                        self.perform(action);
                    }
                } else {
                    self.pending = None;
                }
            }
            Some("discard") => {
                // Don't clear `dirty` here: if the Open dialog is then
                // cancelled, the edits are still on screen and must still
                // count as unsaved. Each action clears it itself once it
                // really replaces the text (and Quit uses allow_close).
                if let Some(action) = self.pending.take() {
                    self.perform(action);
                }
            }
            Some(_) => self.pending = None,
            None => {}
        }
    }

    // ----- publish check -------------------------------------------------

    /// What the Publish check window asked for.
    fn publish_action(&mut self, action: PublishAction, findings: &[publish::Finding]) {
        match action {
            PublishAction::GoTo(range) => {
                // Show it in the editor, selected.
                if self.layout == Layout::Preview {
                    self.set_layout(Layout::Split);
                }
                self.find.open = false;
                self.refocus_selection = Some(editor::select(&self.ctx, &self.text, range.clone()));
                self.refocus = 2;
                self.scroll_to = Some(range);
            }
            PublishAction::Convert(i) => {
                // Just that one: it's the finding at that spot in the text.
                let Some(range) = findings.get(i).map(|f| f.range.clone()) else { return };
                self.convert_addresses(findings, |f| f.range == range);
            }
            PublishAction::ConvertAll(kind) => self.convert_addresses(findings, |f| f.kind == kind),
            PublishAction::ScrubAll { note } => {
                // Everything, plus the note, as ONE undo step: Ctrl+Z puts
                // the whole document back the way it was.
                let before = self.text.clone();
                let (scrubbed, n) = publish::convert(&self.text, findings, |_| true);
                self.text = scrubbed;
                let noted = note && self.add_note();
                self.record_edit(before);
                self.status = format!(
                    "Scrubbed {n} item{}{} (Ctrl+Z undoes it)",
                    if n == 1 { "" } else { "s" },
                    if noted { " and added the note" } else { "" }
                );
            }
            PublishAction::InsertNote => {
                let before = self.text.clone();
                if self.add_note() {
                    self.record_edit(before);
                    self.status = "Added the \"scrubbed\" note (Ctrl+Z undoes it)".into();
                } else {
                    self.status = "The document already has that note".into();
                }
            }
        }
    }

    /// Put the "scrubbed" note into the text. False if it was already there
    /// (or the file can't take one).
    fn add_note(&mut self) -> bool {
        match publish::with_note(&self.text).map(|(text, _)| text) {
            Some(text) => {
                self.text = text;
                true
            }
            None => false,
        }
    }

    /// Swap the chosen public addresses for documentation addresses
    /// (one undo step: Ctrl+Z puts them all back).
    fn convert_addresses(&mut self, findings: &[publish::Finding], pick: impl Fn(&publish::Finding) -> bool) {
        let (text, n) = publish::convert(&self.text, findings, pick);
        let before = std::mem::replace(&mut self.text, text);
        self.record_edit(before);
        self.status = format!("Converted {n} address{} to documentation ranges (Ctrl+Z undoes it)", if n == 1 { "" } else { "es" });
    }

    // ----- the two panes ---------------------------------------------------

    /// Toolbar + find bar + editor.
    fn editor_pane(&mut self, ui: &mut egui::Ui) {
        if let Some(action) = editor::toolbar(ui) {
            self.format(action);
        }
        ui.separator();
        if self.find.open {
            let count = self.marks.ranges.len();
            if let Some(action) = self.find.show(ui, count, self.marks.current) {
                self.find_action(action);
            }
            ui.separator();
        }
        // The editor gets the keyboard back only when the find box
        // doesn't want it.
        let refocus = if self.refocus > 0 && !self.find.open { self.refocus_selection } else { None };
        let view = editor::EditorView {
            theme: &self.theme,
            mono: self.mono,
            refocus,
            marks: &self.marks,
            scroll_to: self.scroll_to.take(), // only scroll once
            scroll_top: std::mem::take(&mut self.scroll_top_editor),
            text_size: self.text_size,
            kept_selection: self.last_selection,
            spell: None,
            map: self.doc_map,
        };
        // Spelling is worked out for the text as it is before this frame's
        // typing; the editor checks it again next frame.
        let view = if self.spell_on {
            self.spell.refresh(&self.text);
            editor::EditorView { spell: Some(&self.spell), ..view }
        } else {
            view
        };
        let shown = editor::show(ui, &mut self.text, &mut self.look, view);
        if shown.changed {
            self.dirty = true;
            // Text pasted or dropped in can bring a stray "\r" (^M) with it.
            if self.text.contains('\r') {
                self.text = file_ops::normalize_newlines(std::mem::take(&mut self.text));
            }
        }
        // The preview follows only when the editor actually moved, so the
        // reader can still scroll the preview on its own.
        self.follow_preview = shown.top != self.editor_top;
        self.editor_top = shown.top;
        // Only while the editor had the keyboard: once a menu takes it,
        // keep the last one rather than losing it.
        if shown.selection.is_some() {
            self.last_selection = shown.selection;
        }
        self.refocus = self.refocus.saturating_sub(1);
        if let Some(item) = shown.menu {
            self.menu_item(item);
        }
    }

    /// Something picked in the editor's right-click menu.
    fn menu_item(&mut self, item: editor::MenuItem) {
        use editor::MenuItem;
        match item {
            MenuItem::SelectAll => {
                self.refocus_selection = Some(editor::select(&self.ctx, &self.text, 0..self.text.len()));
                self.refocus = 2;
            }
            MenuItem::Format(action) => self.format(action),
            MenuItem::Replace(range, word) => {
                // Only if the text is still what the menu was opened on.
                if self.text.get(range.clone()).is_some() {
                    let before = self.text.clone();
                    self.text.replace_range(range.clone(), &word);
                    let end = range.start + word.len();
                    self.refocus_selection = Some(editor::select(&self.ctx, &self.text, end..end));
                    self.refocus = 2;
                    self.record_edit(before);
                }
            }
            MenuItem::AddWord(word) => {
                self.spell.add(&word);
                self.status = format!("Added \"{word}\" to your dictionary");
            }
            MenuItem::IgnoreWord(word) => self.spell.ignore(&word),
            // Done in the editor: the window sends the text box a cut, copy
            // or paste, exactly like Ctrl+X / Ctrl+C / Ctrl+V.
            MenuItem::Cut | MenuItem::Copy | MenuItem::Paste => {}
        }
    }

    /// The outline: every heading in the document, click one to jump to it.
    ///
    /// The headings are worked out fresh each frame, so the list follows your
    /// typing. It is one pass over the lines, which is cheap next to laying
    /// the text out.
    fn outline_pane(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Outline").strong());
        ui.separator();

        let headings = outline::headings(&self.text);
        if headings.is_empty() {
            ui.weak("No headings yet");
            ui.add_space(4.0);
            ui.weak("Start a line with # to make one.");
            return;
        }

        // Collect the click and act on it after the list: the closure below
        // already has the Ui borrowed.
        let mut go_to = None;
        egui::ScrollArea::vertical().id_salt("outline").show(ui, |ui| {
            for heading in &headings {
                ui.horizontal(|ui| {
                    // One step of indent per heading level, so the shape of
                    // the document shows.
                    ui.add_space(f32::from(heading.level - 1) * 12.0);
                    if ui.link(&heading.text).clicked() {
                        go_to = Some(heading.start);
                    }
                });
            }
        });
        if let Some(start) = go_to {
            self.jump_to(start);
        }
    }

    /// Put the cursor at a byte position and scroll the editor to it
    /// (what clicking a heading in the outline does).
    fn jump_to(&mut self, start: usize) {
        // Nothing to scroll in Preview only: show the editor, as Find does.
        if self.layout == Layout::Preview {
            self.set_layout(Layout::Split);
        }
        self.refocus_selection = Some(editor::select(&self.ctx, &self.text, start..start));
        self.refocus = 2;
        self.scroll_to = Some(start..start);
    }

    /// The rendered preview.
    fn preview_pane(&mut self, ui: &mut egui::Ui) {
        let base = file_ops::image_base(self.doc_path().as_deref());
        let view = preview::PreviewView {
            theme: &self.theme,
            image_base: &base,
            scroll_top: std::mem::take(&mut self.scroll_top_preview),
            follow: (self.follow_preview && self.sync_scroll).then_some(self.editor_top),
            text_size: self.text_size,
        };
        preview::show(ui, &mut self.cache, &self.text, view, &mut self.preview_state);
    }

    /// Switch between Editor only / Split / Preview only.
    fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
        if layout == Layout::Preview {
            // The find bar lives above the editor: nothing to search in here.
            self.find.open = false;
            self.update_matches();
        } else {
            self.refocus = 2; // keyboard straight into the editor
        }
    }

    /// Editor / Split / Preview buttons, at the right of the menu bar.
    fn layout_switch(&mut self, ui: &mut egui::Ui) {
        // Drawn right to left, so Preview comes first.
        for layout in [Layout::Preview, Layout::Split, Layout::Editor] {
            let button = egui::Button::selectable(self.layout == layout, layout.label());
            if ui.add(button).on_hover_text(layout.hint()).clicked() {
                self.set_layout(layout);
            }
        }
    }

    // ----- menus ---------------------------------------------------------

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        if ui.add(egui::Button::new("New").shortcut_text("Ctrl+N")).clicked() {
            self.request(Pending::New);
        }
        if ui.add(egui::Button::new("Open...").shortcut_text("Ctrl+O")).clicked() {
            self.request(Pending::Open);
        }
        ui.menu_button("Open Recent", |ui| {
            if self.recent.is_empty() {
                ui.weak("No recent files");
            }
            // Pick first, act after the loop: we can't change the list
            // while we're still reading it.
            let mut chosen = None;
            for path in &self.recent {
                // Name + folder in the menu; hover for the full path.
                let item = ui.button(file_ops::recent_label(path)).on_hover_text(path.display().to_string());
                if item.clicked() {
                    chosen = Some(path.clone());
                }
            }
            if !self.recent.is_empty() {
                ui.separator();
                if ui.button("Clear list").clicked() {
                    self.recent.clear();
                }
            }
            if let Some(path) = chosen {
                self.request(Pending::OpenPath(path));
            }
        });
        if ui.add(egui::Button::new("Save").shortcut_text("Ctrl+S")).clicked() {
            self.save();
        }
        if ui.add(egui::Button::new("Save As...").shortcut_text("Ctrl+Shift+S")).clicked() {
            self.save_as();
        }
        ui.separator();
        if ui.button("Quit").clicked() {
            self.request(Pending::Quit);
        }
    }

    fn edit_menu(&mut self, ui: &mut egui::Ui) {
        if ui.add(egui::Button::new("Find...").shortcut_text("Ctrl+F")).clicked() {
            self.open_find(false);
        }
        if ui.add(egui::Button::new("Replace...").shortcut_text("Ctrl+H")).clicked() {
            self.open_find(true);
        }
    }

    /// View > Text size: kept between the smallest and largest allowed.
    fn set_text_size(&mut self, size: f32) {
        let size = size.clamp(*editor::TEXT_SIZES.start(), *editor::TEXT_SIZES.end());
        if size != self.text_size {
            self.text_size = size;
            // The preview remembers how tall each piece was, to skip drawing
            // what's off screen; at a new size those heights are wrong.
            self.preview_state = Default::default();
        }
    }

    fn view_menu(&mut self, ui: &mut egui::Ui) {
        for layout in [Layout::Editor, Layout::Split, Layout::Preview] {
            if ui.radio(self.layout == layout, layout.menu_label()).clicked() {
                self.set_layout(layout);
            }
        }
        ui.separator();
        // Zoom In / Zoom Out / Reset Zoom, with their shortcuts.
        egui::gui_zoom::zoom_menu_buttons(ui);
        ui.separator();
        ui.menu_button("Theme", |ui| {
            for (pref, label) in [
                (ThemePreference::Dark, "Dark"),
                (ThemePreference::Light, "Light"),
                (ThemePreference::System, "Follow system"),
            ] {
                if ui.radio(self.theme_pref == pref, label).clicked() {
                    self.theme_pref = pref;
                    ui.ctx().set_theme(pref);
                }
            }
        });
        ui.checkbox(&mut self.sync_scroll, "Preview follows the editor")
            .on_hover_text("Scrolling the editor scrolls the preview to the same place");
        ui.checkbox(&mut self.outline, "Outline panel")
            .on_hover_text("The document's headings, on the left - click one to jump to it");
        ui.checkbox(&mut self.doc_map, "Document map")
            .on_hover_text("A zoomed-out view of the whole document on the editor's right edge - click or drag it to scroll");
        ui.checkbox(&mut self.spell_on, "Spell check")
            .on_hover_text("Underlines misspelled words in the editor (not in code). Right-click one for suggestions");
        ui.menu_button("Text size", |ui| {
            if ui.button("Larger").clicked() {
                self.set_text_size(self.text_size + 1.0);
            }
            if ui.button("Smaller").clicked() {
                self.set_text_size(self.text_size - 1.0);
            }
            let reset = format!("Reset ({:.0})", editor::DEFAULT_TEXT_SIZE);
            if ui.button(reset).clicked() {
                self.set_text_size(editor::DEFAULT_TEXT_SIZE);
            }
        })
        .response
        .on_hover_text("The size of the document text, the same in the editor and the preview");
        ui.checkbox(&mut self.mono, "Monospace editor font");
        ui.separator();
        if ui.button("Colors...").on_hover_text("Pick the code block colors").clicked() {
            self.colors.open(&self.theme);
        }
        if ui.button("Edit theme.toml").clicked() {
            self.edit_colors();
        }
        if ui.button("Reload colors").clicked() {
            self.reload_colors();
        }
    }
}

/// Spread the preview's heading sizes out.
///
/// egui_commonmark puts every heading between the Body and Heading sizes
/// of the egui style: `# ` gets Heading, and the rest are fractions of the
/// gap down to Body. egui ships with 12.5 and 18, so the whole range is
/// 5.5 points and `#`, `##`, `###` and `####` all come out within a few
/// points of each other - you can't tell which level you picked. A taller
/// Heading size opens the gap up. Nothing else in the app uses this style.
fn heading_sizes(ctx: &egui::Context) {
    // Both themes: egui keeps a separate style for dark and light, and
    // View > Theme switches between them.
    ctx.all_styles_mut(|style| {
        if let Some(font) = style.text_styles.get_mut(&egui::TextStyle::Heading) {
            font.size = 28.0;
        }
    });
}

/// What the main area shows: the editor, the preview, or both side by side.
#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Editor,
    Split,
    Preview,
}

impl Layout {
    /// Name on the switch buttons.
    fn label(self) -> &'static str {
        match self {
            Layout::Editor => "Editor",
            Layout::Split => "Split",
            Layout::Preview => "Preview",
        }
    }

    /// Name in the View menu, with its shortcut.
    fn menu_label(self) -> &'static str {
        match self {
            Layout::Editor => "Editor only    Ctrl+1",
            Layout::Split => "Editor + preview    Ctrl+2",
            Layout::Preview => "Preview only    Ctrl+3",
        }
    }

    /// Tooltip on the switch buttons.
    fn hint(self) -> &'static str {
        match self {
            Layout::Editor => "Editor only (Ctrl+1)",
            Layout::Split => "Editor and preview side by side (Ctrl+2)",
            Layout::Preview => "Preview only (Ctrl+3)",
        }
    }

    /// Saved as a word in the settings, like the theme.
    fn name(self) -> &'static str {
        match self {
            Layout::Editor => "editor",
            Layout::Split => "split",
            Layout::Preview => "preview",
        }
    }

    fn from_name(name: &str) -> Layout {
        match name {
            "editor" => Layout::Editor,
            "preview" => Layout::Preview,
            _ => Layout::Split,
        }
    }
}

/// View > Theme is saved as a word, so the settings file stays readable.
fn pref_name(pref: ThemePreference) -> &'static str {
    match pref {
        ThemePreference::Dark => "dark",
        ThemePreference::Light => "light",
        ThemePreference::System => "system",
    }
}

fn pref_from_name(name: &str) -> ThemePreference {
    match name {
        "light" => ThemePreference::Light,
        "system" => ThemePreference::System,
        _ => ThemePreference::Dark,
    }
}

/// `impl eframe::App for MdReader` = "MdReader is an eframe app".
/// eframe calls `ui` every frame and hands us the whole window as `ui`.
impl eframe::App for MdReader {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // The Context is egui's shared state (input, clipboard, window).
        // Cloning it is cheap - it's just another handle to the same thing.
        let ctx = ui.ctx().clone();

        // Light or dark right now (with "Follow system" this can change
        // while the app is running). The code colors follow it.
        self.theme.dark = ctx.theme() == egui::Theme::Dark;

        // Closing the window with unsaved changes: stop and ask first.
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }

        // Shortcuts only when no dialog is open.
        if self.pending.is_none() && !self.about.open {
            self.shortcuts(&ctx);
        }

        // --- menu bar: File · Edit · View ... ⓘ ---
        // In the light theme the menu row gets its own darker band, so it
        // stands apart from the toolbar below it. (Dark theme: egui's default.)
        let mut menu_frame = egui::Frame::side_top_panel(&ctx.global_style());
        if !self.theme.dark {
            menu_frame = menu_frame.fill(crate::theme::LIGHT_MENU_BAR);
        }
        egui::Panel::top("menu").frame(menu_frame).show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| self.file_menu(ui));
                ui.menu_button("Edit", |ui| self.edit_menu(ui));
                ui.menu_button("View", |ui| self.view_menu(ui));
                ui.menu_button("Tools", |ui| {
                    let item = egui::Button::new("Publish check...").shortcut_text("Ctrl+Shift+P");
                    if ui.add(item).on_hover_text("Find public IPs and secrets before sharing").clicked() {
                        self.publish.open = true;
                    }
                });
                // ⓘ at the far right: one click opens the About window.
                // Right side, from the far right: ⓘ, then Preview / Split / Editor.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if about::info_button(ui).on_hover_text("About Markdown CFG").clicked() {
                        self.about.open = true;
                    }
                    ui.add_space(12.0);
                    self.layout_switch(ui);
                });
            });
        });

        // --- status bar ---
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                // Hover the status bar to see the full path of the open file.
                let status = ui.label(&self.status);
                if let Some(path) = &self.path {
                    status.on_hover_text(path.display().to_string());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("Zoom {:.0}%", ctx.zoom_factor() * 100.0));
                    ui.separator();
                    // Text size: drawn right to left, so "+" comes first.
                    if ui.small_button("+").on_hover_text("Larger text").clicked() {
                        self.set_text_size(self.text_size + 1.0);
                    }
                    ui.label(format!("Text {:.0}", self.text_size))
                        .on_hover_text("Document text size, the same in the editor and the preview (View > Text size)");
                    if ui.small_button("-").on_hover_text("Smaller text").clicked() {
                        self.set_text_size(self.text_size - 1.0);
                    }
                });
            });
        });

        // Search the text again: typing may have moved or removed matches.
        self.update_matches();

        // --- the outline, on the far left of whatever layout is on ---
        if self.outline {
            egui::Panel::left("outline_panel")
                .resizable(true)
                .default_size(200.0)
                .size_range(120.0..=400.0)
                .show(ui, |ui| self.outline_pane(ui));
        }

        // --- the main area: editor, preview, or both side by side ---
        match self.layout {
            Layout::Split => {
                // Editor on the left (drag the divider to resize). The divider
                // can move between 25% and 75% of the window width, so neither
                // side can be squashed to nothing.
                let width = ctx.content_rect().width();
                egui::Panel::left("editor_panel")
                    .resizable(true)
                    .default_size(width / 2.0)
                    .size_range(width * 0.25..=width * 0.75)
                    .show(ui, |ui| self.editor_pane(ui));
                // Preview takes the rest.
                egui::CentralPanel::default().show(ui, |ui| self.preview_pane(ui));
            }
            Layout::Editor => {
                egui::CentralPanel::default().show(ui, |ui| self.editor_pane(ui));
            }
            Layout::Preview => {
                egui::CentralPanel::default().show(ui, |ui| self.preview_pane(ui));
            }
        }

        self.follow_preview = false; // one frame only

        // --- dialogs (drawn last so they sit on top) ---
        if let Some(action) = self.colors.show(&ctx, &mut self.theme) {
            self.colors_action(action);
        }
        if self.publish.open {
            // Scan fresh each frame while the window is open, so the list
            // follows your edits.
            let findings = publish::scan_doc(&self.text, false);
            if let Some(action) = self.publish.show(&ctx, &self.text, &findings) {
                self.publish_action(action, &findings);
            }
        }
        self.about.show(&ctx);
        self.unsaved_prompt(&ctx);

        // A click on a link to another local .md file opens it here.
        self.follow_links(&ctx);

        // Window title last, so it reflects anything done this frame
        // (e.g. a file just opened). Only send it when it changes -
        // sending it every frame would make egui redraw nonstop (high CPU).
        let title = self.title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    /// Called by eframe when closing (and every so often): remember the
    /// zoom, editor font, theme and recent files.
    /// Window size and position are remembered automatically.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "zoom", &self.ctx.zoom_factor());
        eframe::set_value(storage, "mono", &self.mono);
        eframe::set_value(storage, "text_size", &self.text_size);
        eframe::set_value(storage, "outline", &self.outline);
        eframe::set_value(storage, "doc_map", &self.doc_map);
        eframe::set_value(storage, "spell_check", &self.spell_on);
        eframe::set_value(storage, "spell_words", &self.spell.added_words());
        eframe::set_value(storage, "sync_scroll", &self.sync_scroll);
        eframe::set_value(storage, "theme", &pref_name(self.theme_pref));
        eframe::set_value(storage, "layout", &self.layout.name());
        eframe::set_value(storage, "recent", &self.recent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The welcome page must have plain "\n" line endings even when git
    /// checked welcome.md out with "\r\n" (Windows): a "\r" left in shows in
    /// the editor as a stray character at the end of every line.
    #[test]
    fn welcome_has_no_carriage_returns() {
        assert!(!WELCOME.contains('\r'));
        assert!(WELCOME.starts_with("# Welcome"));
    }
}
