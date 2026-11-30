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
        None => format!("file://{}", image.to_string_lossy().replace('\\', "/")),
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

/// "\r\n" -> "\n". Returns the new text and whether any "\r\n" was found.
fn to_lf(text: String) -> (String, bool) {
    if text.contains("\r\n") {
        (text.replace("\r\n", "\n"), true)
    } else {
        (text, false) // nothing to change: no copy needed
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
        Some(dir) if !dir.as_os_str().is_empty() => format!("file://{}/", dir.display()),
        _ => "file://".to_string(),
    }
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
    fn line_endings() {
        assert_eq!(to_lf("a\r\nb\r\n".into()), ("a\nb\n".to_string(), true));
        assert_eq!(to_lf("a\nb\n".into()), ("a\nb\n".to_string(), false));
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
