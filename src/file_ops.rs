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

pub fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("Couldn't open {}: {e}", name(path)))
}

pub fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("Couldn't save {}: {e}", name(path)))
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
}
