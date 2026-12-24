//! What differs between Linux, macOS and Windows: the main shortcut key and
//! where a bundled app finds the data of the libraries it brings along.

use gtk::gdk::ModifierType;

/// The key of most shortcuts: Command on a Mac, Ctrl elsewhere.
#[cfg(target_os = "macos")]
pub const MAIN_KEY: ModifierType = ModifierType::META_MASK;
#[cfg(not(target_os = "macos"))]
pub const MAIN_KEY: ModifierType = ModifierType::CONTROL_MASK;

/// A shortcut of the command table as this system writes it.
pub fn accel(keys: &str) -> String {
    // Ctrl+Tab changes tabs on a Mac too.
    if cfg!(target_os = "macos") && !keys.ends_with("Tab") { keys.replace("<Ctrl>", "<Meta>") } else { keys.to_string() }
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
