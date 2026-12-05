//! Open / Save dialogs and reading/writing files.
//!
//! `Result<T, String>` means "either Ok(value) or Err(message)".
//! Rust makes you deal with errors explicitly instead of throwing
//! exceptions - the caller decides what to show the user.

use std::path::{Path, PathBuf};

/// Show the Open dialog. None if the user pressed Cancel.
pub fn pick_open() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Markdown", &["md", "markdown", "txt"])
        .add_filter("All files", &["*"])
        .pick_file()
}

/// Show the Save As dialog. None if the user pressed Cancel.
pub fn pick_save(current: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().add_filter("Markdown", &["md"]);
    if let Some(path) = current {
        if let Some(dir) = path.parent() {
            dialog = dialog.set_directory(dir);
        }
        if let Some(name) = path.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
    } else {
        dialog = dialog.set_file_name("untitled.md");
    }
    dialog.save_file()
}

/// Show the Open dialog for an image. None if the user pressed Cancel.
pub fn pick_image(start_in: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "gif"]);
    if let Some(dir) = start_in.and_then(|p| p.parent()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_file()
}

/// How to write an image's location inside the .md file:
/// - image in the same folder as the .md file (or below it): a relative
///   path like `images/core.png`, so it still works if the folder moves
/// - otherwise (or the .md isn't saved yet): the full path as file://...
///
/// Paths with spaces get <angle brackets>, which Markdown needs.
pub fn image_link(image: &Path, doc: Option<&Path>) -> String {
    let relative = doc
        .and_then(|d| d.parent())
        .and_then(|dir| image.strip_prefix(dir).ok());
    let link = match relative {
        Some(rel) => rel.to_string_lossy().replace('\\', "/"),
        None => file_url(image),
    };
    if link.contains(' ') { format!("<{link}>") } else { link }
}

/// Just the file name ("notes.md"), for messages. Full paths stay out of
/// the status bar so screenshots never show your folders or username.
pub fn name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// Read a file. Returns the text with plain "\n" line endings, plus
/// whether the file used Windows "\r\n" endings (so Save can put them back).
///
/// Why: the editor, toolbar and highlighters all look for "\n". A stray
/// "\r" at the end of every line would throw them off, e.g. a "```" fence
/// wouldn't be seen as closing.
pub fn read(path: &Path) -> Result<(String, bool), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Couldn't open {}: {e}", name(path)))?;
    Ok(to_lf(text))
}

/// Write a file. `crlf`: use Windows "\r\n" line endings (the file had them
/// when it was opened), otherwise plain "\n".
pub fn write(path: &Path, text: &str, crlf: bool) -> Result<(), String> {
    let out = if crlf { text.replace('\n', "\r\n") } else { text.to_string() };
    std::fs::write(path, out).map_err(|e| format!("Couldn't save {}: {e}", name(path)))
}

/// Every line ending -> "\n". Returns the new text and whether the text used
/// Windows "\r\n" endings (so Save can put them back).
fn to_lf(text: String) -> (String, bool) {
    // Notepad and PowerShell can start a UTF-8 file with an invisible
    // "byte order mark" (BOM). Left in, it sits in front of the first line,
    // so a `# Title` there isn't seen as a heading by the editor or the
    // preview. Markdown doesn't need it, so it's dropped (and not written
    // back on save: UTF-8 without a BOM is what every Markdown reader expects).
    let text = match text.strip_prefix('\u{FEFF}') {
        Some(rest) => rest.to_string(),
        None => text,
    };
    let crlf = text.contains("\r\n");
    (normalize_newlines(text), crlf)
}

/// Make sure the text has no "\r" (carriage return, shown as ^M) left in it:
///   "\r\n"   (Windows)                -> "\n"
///   "\r\r\n" (a Windows ending doubled up by some tools) -> "\n"
///   "\r"     on its own (old Mac files, some pastes)    -> "\n"
///
/// A "\r" left in the editor shows as an invisible character at the end of
/// the line: it looks like a space or an extra line, and deleting around it
/// behaves strangely. Everything in the app expects plain "\n".
pub fn normalize_newlines(text: String) -> String {
    if !text.contains('\r') {
        return text; // the usual case: nothing to do, no copy
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\r' {
            out.push(c);
            continue;
        }
        // A run of \r: if a \n follows, the \n ends the line; otherwise the
        // \r itself was the line ending.
        while chars.peek() == Some(&'\r') {
            chars.next();
        }
        if chars.peek() != Some(&'\n') {
            out.push('\n');
        }
    }
    out
}

/// What kind of document is open, judged by the file's extension.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DocKind {
    /// A Markdown document (.md, and anything we don't recognize).
    Markdown,
    /// A config or script file shown as one terminal block, colored as this
    /// language - or plain text (None) for .txt / .log. Markdown rules
    /// (lines joining into paragraphs, "---" making headings) don't apply.
    Code(Option<crate::highlight::Lang>),
}

/// The kind of document for a file: Cisco configs and scripts are shown as
/// they are, not read as Markdown.
pub fn doc_kind(path: &Path) -> DocKind {
    use crate::highlight::Lang;
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "cisco-ios" | "ios" | "cisco" | "cfg" | "conf" => DocKind::Code(Some(Lang::Cisco)),
        "junos" => DocKind::Code(Some(Lang::Junos)),
        "sh" | "bash" => DocKind::Code(Some(Lang::Bash)),
        "yml" | "yaml" => DocKind::Code(Some(Lang::Yaml)),
        "json" => DocKind::Code(Some(Lang::Json)),
        "py" => DocKind::Code(Some(Lang::Python)),
        "j2" | "jinja" | "jinja2" => DocKind::Code(Some(Lang::Jinja)),
        "txt" | "log" => DocKind::Code(None),
        _ => DocKind::Markdown, // .md, .markdown, no extension, anything else
    }
}

/// How many files File > Open Recent remembers.
pub const RECENT_MAX: usize = 10;

/// Put `path` at the top of the recent-files list: removes it if it was
/// already in the list (so it only appears once) and drops the oldest
/// entries past RECENT_MAX.
pub fn add_recent(list: &mut Vec<PathBuf>, path: &Path) {
    list.retain(|p| !same_path(p, path));
    list.insert(0, path.to_path_buf());
    list.truncate(RECENT_MAX);
}

/// Are these the same file? Windows ignores upper/lower case in file
/// names (C:\Notes\a.md is the same file as c:\notes\A.md); Linux doesn't.
pub fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// The label for a recent file in the menu: "notes.md  (site-docs)",
/// i.e. the file name plus the folder it's in, so two README.md files
/// can be told apart without showing the whole path.
pub fn recent_label(path: &Path) -> String {
    let folder = path.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned());
    match folder {
        Some(folder) => format!("{}  ({folder})", name(path)),
        None => name(path),
    }
}

/// The folder a file is in, written as a file:// prefix, so images
/// like ![](img/diagram.png) load relative to the .md file.
pub fn image_base(path: Option<&Path>) -> String {
    match path.and_then(|p| p.parent()) {
        Some(dir) if !dir.as_os_str().is_empty() => format!("{}/", file_url(dir)),
        _ => "file://".to_string(),
    }
}

/// A path written as a `file://` URL.
///
/// Windows paths use `\` and start with a drive letter (`C:\notes`), but a
/// URL needs `/`, and the drive has to come after a slash of its own:
/// `file:///C:/notes`. Without that leading slash egui reads everything
/// after `file://` as a network share name and looks for `\\C:\notes`,
/// so images beside the document never load. On Linux the path already
/// starts with `/`, so it comes out as it always did.
fn file_url(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    if path.starts_with('/') {
        format!("file://{path}")
    } else {
        format!("file:///{path}")
    }
}

/// What a link clicked in the preview points at.
#[derive(Debug, PartialEq)]
pub enum Target {
    /// Another Markdown file on this computer, at this path.
    File(PathBuf),
    /// A Markdown file beside the current one - but this document has not
    /// been saved anywhere yet, so there is no folder to look in.
    NoFolder,
    /// A web address, an e-mail, a heading anchor, an image: not ours to open.
    Elsewhere,
}

/// Where a link in the preview goes.
///
/// `doc` is the file being edited, so a plain `notes.md` means "the one
/// next to this file".
pub fn link_target(link: &str, doc: Option<&Path>) -> Target {
    // Drop #heading and ?query: they say where to look *inside* a file.
    let link = link.split(['#', '?']).next().unwrap_or("");
    let link = decode(link);

    // http:, https:, mailto:, file:... - anything with a scheme belongs to
    // the browser. Two letters or more, so "C:/notes.md" stays a path.
    let scheme = link.split(':').next().unwrap_or("");
    let has_scheme = scheme.len() >= 2
        && scheme.len() < link.len()
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    if link.is_empty() || has_scheme {
        return Target::Elsewhere;
    }

    // Only Markdown: a link to a .png or a .pdf isn't something we can show.
    let markdown = Path::new(&link)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"));
    if !markdown {
        return Target::Elsewhere;
    }

    let link = PathBuf::from(link);
    if link.is_absolute() {
        return Target::File(link);
    }
    match doc.and_then(|d| d.parent()) {
        Some(dir) if !dir.as_os_str().is_empty() => Target::File(dir.join(link)),
        _ => Target::NoFolder,
    }
}

/// Turn `%20` and friends back into characters: Markdown links write a
/// space that way, and the file still has to be found on disk.
fn decode(link: &str) -> String {
    let bytes = link.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // One byte, written as "%" and two hex digits.
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(high * 16 + low);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    // Not valid UTF-8 after decoding: leave the link as it was written.
    String::from_utf8(out).unwrap_or_else(|_| link.to_string())
}

/// One hex digit as a number, or None if it isn't one.
fn hex(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_links() {
        let doc = Path::new("/home/ron/notes/site.md");
        assert_eq!(image_link(Path::new("/home/ron/notes/img/core.png"), Some(doc)), "img/core.png");
        assert_eq!(image_link(Path::new("/tmp/x.png"), Some(doc)), "file:///tmp/x.png");
        assert_eq!(image_link(Path::new("/tmp/x.png"), None), "file:///tmp/x.png");
        assert_eq!(image_link(Path::new("/home/ron/notes/rack photo.png"), Some(doc)), "<rack photo.png>");
    }

    #[test]
    fn windows_paths_become_proper_file_urls() {
        // egui reads anything after file:// that doesn't start with a slash
        // as a network share, so the drive letter needs one in front of it.
        assert_eq!(file_url(Path::new(r"C:\Users\ron\notes")), "file:///C:/Users/ron/notes");
        assert_eq!(file_url(Path::new("/home/ron/notes")), "file:///home/ron/notes");
        // And the same through the two callers.
        assert_eq!(
            image_base(Some(Path::new(r"C:\Users\ron\notes\site.md"))),
            // On Linux a backslash is an ordinary character, so the whole
            // thing is one file name with no parent: only the Windows build
            // splits it. Either way the URL is well formed.
            if cfg!(windows) { "file:///C:/Users/ron/notes/" } else { "file://" }
        );
    }

    #[test]
    fn recent_files() {
        let mut list = Vec::new();
        add_recent(&mut list, Path::new("/notes/a.md"));
        add_recent(&mut list, Path::new("/notes/b.md"));
        add_recent(&mut list, Path::new("/notes/a.md")); // opened again: moves to the top
        assert_eq!(list, vec![PathBuf::from("/notes/a.md"), PathBuf::from("/notes/b.md")]);
        for i in 0..20 {
            add_recent(&mut list, Path::new(&format!("/notes/{i}.md")));
        }
        assert_eq!(list.len(), RECENT_MAX);
        assert_eq!(list[0], PathBuf::from("/notes/19.md"));
        assert_eq!(recent_label(Path::new("/docs/site-a/README.md")), "README.md  (site-a)");
    }

    #[test]
    fn links_to_local_markdown() {
        let doc = Path::new("/home/ron/notes/site.md");
        let at = |link: &str| link_target(link, Some(doc));
        let file = |p: &str| Target::File(PathBuf::from(p));

        assert_eq!(at("notes.md"), file("/home/ron/notes/notes.md"));
        assert_eq!(at("sub/notes.md"), file("/home/ron/notes/sub/notes.md"));
        assert_eq!(at("/elsewhere/notes.md"), file("/elsewhere/notes.md"));
        assert_eq!(at("NOTES.MD"), file("/home/ron/notes/NOTES.MD"));
        assert_eq!(at("notes.markdown"), file("/home/ron/notes/notes.markdown"));
        // A heading in another file: open the file, ignore the heading.
        assert_eq!(at("notes.md#vlans"), file("/home/ron/notes/notes.md"));
        // Spaces are written as %20 in a link.
        assert_eq!(at("core%20switch.md"), file("/home/ron/notes/core switch.md"));
    }

    #[test]
    fn links_we_leave_alone() {
        let doc = Path::new("/home/ron/notes/site.md");
        let at = |link: &str| link_target(link, Some(doc));

        assert_eq!(at("https://example.com/page.md"), Target::Elsewhere);
        assert_eq!(at("mailto:someone@example.com"), Target::Elsewhere);
        assert_eq!(at("#just-a-heading"), Target::Elsewhere);
        assert_eq!(at("diagram.png"), Target::Elsewhere);
        assert_eq!(at("notes.txt"), Target::Elsewhere);
        assert_eq!(at(""), Target::Elsewhere);
    }

    #[test]
    fn a_relative_link_needs_a_saved_file() {
        assert_eq!(link_target("notes.md", None), Target::NoFolder);
        // An absolute one works even then. What counts as absolute differs:
        // on Windows a path needs a drive letter, so "/notes/a.md" there is
        // relative to the current drive and we still can't place it.
        let absolute = if cfg!(windows) { r"C:\notes\a.md" } else { "/notes/a.md" };
        assert_eq!(link_target(absolute, None), Target::File(PathBuf::from(absolute)));
        if cfg!(windows) {
            assert_eq!(link_target("/notes/a.md", None), Target::NoFolder);
        }
    }

    #[test]
    fn line_endings() {
        assert_eq!(to_lf("a\r\nb\r\n".into()), ("a\nb\n".to_string(), true));
        assert_eq!(to_lf("a\nb\n".into()), ("a\nb\n".to_string(), false));
    }

    #[test]
    fn kinds_of_document() {
        use crate::highlight::Lang;
        let kind = |name: &str| doc_kind(Path::new(name));
        assert_eq!(kind("CORE-SW1.cisco-ios"), DocKind::Code(Some(Lang::Cisco)));
        assert_eq!(kind("edge.CFG"), DocKind::Code(Some(Lang::Cisco))); // any case
        assert_eq!(kind("r2.junos"), DocKind::Code(Some(Lang::Junos)));
        assert_eq!(kind("backup.sh"), DocKind::Code(Some(Lang::Bash)));
        assert_eq!(kind("hosts.yml"), DocKind::Code(Some(Lang::Yaml)));
        assert_eq!(kind("api.json"), DocKind::Code(Some(Lang::Json)));
        assert_eq!(kind("show-run.txt"), DocKind::Code(None));
        assert_eq!(kind("notes.md"), DocKind::Markdown);
        assert_eq!(kind("README"), DocKind::Markdown);
    }

    #[test]
    fn byte_order_mark_is_dropped() {
        // A file saved by Notepad/PowerShell as "UTF-8 with BOM".
        let (text, crlf) = to_lf("\u{FEFF}# Title\r\n\r\ntext\r\n".into());
        assert_eq!(text, "# Title\n\ntext\n"); // first line is a heading again
        assert!(crlf);
    }

    #[test]
    fn no_carriage_return_survives() {
        let n = |s: &str| normalize_newlines(s.to_string());
        assert_eq!(n("## Cisco\r\n\r\ntext"), "## Cisco\n\ntext"); // Windows
        assert_eq!(n("a\r\r\nb"), "a\nb"); // doubled-up Windows ending
        assert_eq!(n("a\rb\r"), "a\nb\n"); // old Mac / lone \r
        assert_eq!(n("plain\ntext"), "plain\ntext"); // untouched
        // A doubled ending still counts as a Windows file for saving.
        assert_eq!(to_lf("a\r\r\nb\r\n".into()), ("a\nb\n".to_string(), true));
    }

    #[test]
    fn crlf_round_trip() {
        // Open a Windows-style file, save it, and get the same bytes back.
        let dir = std::env::temp_dir().join(format!("mdcfg-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("crlf.md");
        let original = "# Title\r\n\r\n```cisco\r\nhostname R1\r\n```\r\n";
        std::fs::write(&file, original).unwrap();

        let (text, crlf) = read(&file).unwrap();
        assert!(crlf && !text.contains('\r'));
        write(&file, &text, crlf).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), original);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
