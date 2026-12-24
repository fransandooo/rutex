//! What differs between Linux, macOS and Windows: the main shortcut key and
//! where a bundled app finds the data of the libraries it brings along.

use std::path::{Path, PathBuf};

use gtk::gdk::ModifierType;
use gtk::glib;

use crate::i18n::tr;

/// The key of most shortcuts: Command on a Mac, Ctrl elsewhere.
#[cfg(target_os = "macos")]
pub const MAIN_KEY: ModifierType = ModifierType::META_MASK;
#[cfg(not(target_os = "macos"))]
pub const MAIN_KEY: ModifierType = ModifierType::CONTROL_MASK;

/// Fonts for the source, the best one first.
pub const CODE_FONT: &str = if cfg!(target_os = "macos") {
    "\"SF Mono\", Menlo, monospace"
} else if cfg!(windows) {
    "\"Cascadia Mono\", Consolas, monospace"
} else {
    "monospace"
};

/// A shortcut of the command table as this system writes it.
pub fn accel(keys: &str) -> String {
    // Ctrl+Tab changes tabs on a Mac too.
    if cfg!(target_os = "macos") && !keys.ends_with("Tab") { keys.replace("<Ctrl>", "<Meta>") } else { keys.to_string() }
}

/// A text that mentions a shortcut, with this system's keys. `tr` passes every
/// text through here.
#[cfg(target_os = "macos")]
pub fn keys_in(text: &'static str) -> &'static str {
    use std::{cell::RefCell, collections::HashMap};
    thread_local!(static SEEN: RefCell<HashMap<&'static str, &'static str>> = RefCell::default());
    if !text.contains("Ctrl+") {
        return text;
    }
    SEEN.with_borrow_mut(|seen| *seen.entry(text).or_insert_with(|| mac_keys(text).leak()))
}

#[cfg(any(target_os = "macos", test))]
fn mac_keys(text: &str) -> String {
    text.replace("Ctrl+Enter", "⌘↩").replace("Ctrl+Intro", "⌘↩").replace("Ctrl+cli", "⌘-cli").replace("Ctrl+", "⌘")
}

/// `fs::canonicalize`, without the `\\?\` that Windows puts in front and that
/// neither TeX nor Git understand.
pub fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    let full = std::fs::canonicalize(path)?;
    Ok(match full.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(plain) if plain.as_bytes().get(1) == Some(&b':') => plain.into(),
        _ => full,
    })
}

/// Where builds and other files that can be made again go.
pub fn cache_dir() -> PathBuf {
    // On Windows GLib says the browser's cache, which the system empties.
    if cfg!(windows) { glib::user_data_dir().join("rutex").join("cache") } else { glib::user_cache_dir().join("rutex") }
}

/// How to get TeX on this system: the sentence and the command, if there is one.
pub fn how_to_get_tex() -> (&'static str, &'static str) {
    let has = |program: &str| glib::find_program_in_path(program).is_some();
    if cfg!(target_os = "macos") {
        (tr("LaTeX is not installed. Get MacTeX from tug.org/mactex or, with Homebrew, run:"), "brew install --cask mactex-no-gui")
    } else if cfg!(windows) {
        (tr("LaTeX is not installed. Get TeX Live from tug.org/texlive and open rutex again. MiKTeX works too if you also install Perl."), "")
    } else if has("pacman") {
        (tr("LaTeX is not installed. To install it, run:"), "sudo pacman -S --needed texlive-basic texlive-latex texlive-latexrecommended \\\n  texlive-latexextra texlive-fontsrecommended texlive-bibtexextra texlive-mathscience \\\n  texlive-binextra texlive-xetex texlive-luatex texlive-pictures biber")
    } else if has("apt") {
        (tr("LaTeX is not installed. To install it, run:"), "sudo apt install latexmk texlive-latex-extra texlive-fonts-recommended texlive-xetex \\\n  texlive-luatex texlive-bibtex-extra texlive-science biber")
    } else if has("dnf") {
        (tr("LaTeX is not installed. To install it, run:"), "sudo dnf install latexmk texlive-scheme-medium texlive-collection-latexextra \\\n  texlive-collection-bibtexextra biber")
    } else {
        (tr("LaTeX is not installed. Get TeX Live from tug.org/texlive or your system's packages."), "")
    }
}

/// Environment for the program and what it launches. First thing in `main`:
/// the environment can only be changed safely while there is a single thread.
pub fn prepare() {
    #[cfg(target_os = "macos")]
    mac::prepare();
    #[cfg(target_os = "linux")]
    linux::prefer_integrated_gpu();
}

#[cfg(target_os = "macos")]
mod mac {
    use std::env::{set_var, var_os};

    pub fn prepare() {
        // Apps opened from the Finder don't get the shell's PATH, where MacTeX
        // and Homebrew add themselves.
        let mut path = var_os("PATH").unwrap_or_default();
        path.push(":/Library/TeX/texbin:/opt/homebrew/bin:/usr/local/bin");
        // SAFETY: called before any other thread exists.
        unsafe { set_var("PATH", path) };

        // Inside rutex.app the libraries' data is in Contents/Resources.
        let Some(contents) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.to_path_buf())) else { return };
        let resources = contents.join("Resources");
        if !resources.join("share/glib-2.0/schemas/gschemas.compiled").is_file() {
            return;
        }
        // SAFETY: as above.
        unsafe {
            set_var("XDG_DATA_DIRS", resources.join("share"));
            set_var("GSETTINGS_SCHEMA_DIR", resources.join("share/glib-2.0/schemas"));
            set_var("GTK_DATA_PREFIX", &resources);
            set_var("GTK_EXE_PREFIX", &resources);
            // Otherwise GLib loads Homebrew's modules, if there are, and with
            // them a second copy of itself.
            set_var("GIO_MODULE_DIR", resources.join("lib/gio/modules"));
            let loaders = resources.join("lib/gdk-pixbuf-2.0/loaders.cache");
            if loaders.is_file() {
                set_var("GDK_PIXBUF_MODULE_FILE", loaders);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    /// On laptops with an NVIDIA card next to an integrated one, keep GTK on the
    /// integrated GPU: initializing the NVIDIA driver wakes the card (battery) and
    /// adds ~45 MB of memory, for an editor that needs none of it. Skipped when the
    /// user chose a renderer or driver themselves.
    pub fn prefer_integrated_gpu() {
        let set = |v: &str| std::env::var_os(v).is_some();
        if ["GSK_RENDERER", "VK_LOADER_DRIVERS_SELECT", "VK_LOADER_DRIVERS_DISABLE", "__EGL_VENDOR_LIBRARY_FILENAMES", "__NV_PRIME_RENDER_OFFLOAD", "DRI_PRIME"].iter().any(|v| set(v)) {
            return;
        }
        let drivers: Vec<String> = std::fs::read_dir("/sys/class/drm")
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().strip_prefix("card").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit())))
            .filter_map(|e| std::fs::read_link(e.path().join("device/driver")).ok())
            .filter_map(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        let nvidia = drivers.iter().any(|d| d == "nvidia");
        let other = drivers.iter().any(|d| d != "nvidia" && d != "nouveau");
        if nvidia && other {
            // SAFETY: called first thing in main, before any other thread exists.
            unsafe {
                std::env::set_var("VK_LOADER_DRIVERS_DISABLE", "*nvidia*");
                if std::path::Path::new("/usr/share/glvnd/egl_vendor.d/50_mesa.json").is_file() {
                    std::env::set_var("__EGL_VENDOR_LIBRARY_FILENAMES", "/usr/share/glvnd/egl_vendor.d/50_mesa.json");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_shortcuts_in_texts() {
        assert_eq!(mac_keys("only compile with Ctrl+S or Ctrl+Enter"), "only compile with ⌘S or ⌘↩");
        assert_eq!(mac_keys("Ctrl+clic para ir allí"), "⌘-clic para ir allí");
    }

    #[test]
    fn canonical_paths_exist_and_are_plain() {
        let dir = canonical(&std::env::temp_dir()).unwrap();
        assert!(dir.is_dir() && dir.is_absolute() && !dir.to_string_lossy().starts_with(r"\\?"));
    }
}
