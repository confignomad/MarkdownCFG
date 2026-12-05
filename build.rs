// build.rs runs *before* the program is compiled (Cargo does this
// automatically). We use it to capture facts for the About window, so
// they're always correct and never need updating by hand:
//   - the Rust compiler version
//   - the exact versions of the main libraries (read from Cargo.lock)

use std::process::Command;

/// The libraries shown on the About > Libraries tab.
const LIBRARIES: &[&str] = &[
    "eframe", "egui", "egui_commonmark", "pulldown-cmark", "rfd", "serde", "toml", "image", "spellbook",
];

fn main() {
    // "rustc 1.97.0 (2d8144b78 2026-07-07)" -> "1.97.0"
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let version = Command::new(rustc)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.split_whitespace().nth(1).map(str::to_string))
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=MD_READER_RUSTC={version}");

    // Cargo.lock lists every package as:
    //   [[package]]
    //   name = "egui"
    //   version = "0.37.0"
    // We pick out the ones in LIBRARIES -> "egui=0.37.0;rfd=0.18.0;..."
    let lock = std::fs::read_to_string("Cargo.lock").unwrap_or_default();
    let mut found = Vec::new();
    let mut name = "";
    for line in lock.lines() {
        if let Some(n) = line.strip_prefix("name = ") {
            name = n.trim_matches('"');
        } else if let Some(v) = line.strip_prefix("version = ")
            && LIBRARIES.contains(&name)
            && !found.iter().any(|(n, _): &(&str, &str)| *n == name)
        {
            found.push((name, v.trim_matches('"')));
        }
    }
    let list: Vec<String> = found.iter().map(|(n, v)| format!("{n}={v}")).collect();
    println!("cargo:rustc-env=MD_READER_LIBS={}", list.join(";"));

    windows_icon();

    // Re-run this script only when these change.
    println!("cargo:rerun-if-changed=Cargo.lock");
    println!("cargo:rerun-if-changed=assets/icon.ico");
}

/// Windows: embed assets/icon.ico in the .exe. If the Windows resource
/// compiler isn't installed, warn instead of failing the build - the app
/// still works, the .exe just shows the default icon in Explorer.
#[cfg(windows)]
fn windows_icon() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    if let Err(e) = res.compile() {
        println!("cargo:warning=Could not embed the .exe icon: {e}");
    }
}

#[cfg(not(windows))]
fn windows_icon() {}
