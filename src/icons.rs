//! Icons shipped inside the binary, so rutex looks the same on every desktop
//! (system icon themes miss some names or draw them in clashing styles).
//! Drawn by Phosphor Icons (MIT, see data/icons/LICENSE). They are written once
//! to the cache folder, where GTK's icon theme can find and recolor them.

use std::fs;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &str)] = &[$(($name, include_str!(concat!("../data/icons/", $name, "-symbolic.svg")))),*];
    };
}

icons![
    "rx-sidebar", "rx-files", "rx-outline", "rx-search", "rx-library", "rx-notes",
    "rx-folder", "rx-folder-open", "rx-folder-new", "rx-file-new", "rx-file", "rx-file-image",
    "rx-file-bib", "rx-file-pdf", "rx-file-code", "rx-file-data", "rx-star", "rx-play",
    "rx-stop", "rx-ok", "rx-warning", "rx-error", "rx-info", "rx-question",
    "rx-close", "rx-add", "rx-remove", "rx-right", "rx-left", "rx-down",
    "rx-chevron-down", "rx-up", "rx-check", "rx-back", "rx-forward", "rx-more",
    "rx-menu", "rx-export", "rx-download", "rx-sync", "rx-branch", "rx-history",
    "rx-settings", "rx-keyboard", "rx-moon", "rx-sun", "rx-palette", "rx-fullscreen",
    "rx-unfullscreen", "rx-present", "rx-fit-width", "rx-fit-page", "rx-bold", "rx-italic",
    "rx-code", "rx-bullets", "rx-numbers", "rx-math", "rx-sigma", "rx-image",
    "rx-table", "rx-link", "rx-ref", "rx-cite", "rx-heading", "rx-underline",
    "rx-emph", "rx-trash", "rx-copy", "rx-edit", "rx-phone", "rx-word",
    "rx-zip", "rx-diff", "rx-checklist", "rx-spelling", "rx-focus", "rx-split",
    "rx-editor-only", "rx-pdf-only", "rx-command", "rx-terminal", "rx-clean", "rx-window",
    "rx-external", "rx-save", "rx-qr", "rx-users", "rx-bookmark", "rx-replace",
    "rx-regex", "rx-goto", "rx-target", "rx-book", "rx-demo", "rx-template",
    "rx-cv", "rx-letter", "rx-slides", "rx-notes-doc", "rx-thesis", "rx-paper",
    "rx-fold", "rx-unfold", "rx-vim", "rx-language", "rx-row-add", "rx-col-add",
    "rx-row-remove", "rx-col-remove", "rx-align-left", "rx-align-center", "rx-align-right", "rx-lightning",
    "rx-clock", "rx-undo", "rx-cloud", "rx-github", "rx-env", "rx-redo",
    "rx-eye", "rx-system", "rx-lock", "rx-wifi", "rx-arrow-down", "rx-comment",
    "rx-equation", "rx-caret-up", "rx-up",
];

const APP_ICON: &str = include_str!("../data/dev.fran.Rutex.svg");

/// Makes the icons available as `rx-…-symbolic`. Call once there is a display.
pub fn install(display: &gtk::gdk::Display) {
    let base = gtk::glib::user_cache_dir().join("rutex").join("icons");
    let dir = base.join("hicolor/scalable/actions");
    let apps = base.join("hicolor/scalable/apps");
    // The stamp changes with the drawings, so an update refreshes them.
    let stamp = format!("{}-{}", ICONS.len(), ICONS.iter().fold(APP_ICON.len() as u64, |h, (n, s)| h.wrapping_mul(31).wrapping_add((n.len() * 7 + s.len()) as u64)));
    if fs::read_to_string(base.join("stamp")).ok().as_deref() != Some(stamp.as_str()) {
        let _ = fs::remove_dir_all(&base);
        let _ = fs::create_dir_all(&dir).and_then(|_| fs::create_dir_all(&apps));
        for (name, svg) in ICONS {
            let _ = fs::write(dir.join(format!("{name}-symbolic.svg")), svg);
        }
        let _ = fs::write(apps.join("dev.fran.Rutex.svg"), APP_ICON);
        let _ = fs::write(base.join("stamp"), stamp);
    }
    gtk::IconTheme::for_display(display).add_search_path(&base);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `rx-…-symbolic` named in the source is shipped.
    #[test]
    fn all_used_icons_exist() {
        for file in fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap().flatten() {
            let Ok(src) = fs::read_to_string(file.path()) else { continue };
            for part in src.split("\"rx-").skip(1) {
                let name = part.split('"').next().unwrap();
                if let Some(base) = name.strip_suffix("-symbolic") {
                    assert!(ICONS.iter().any(|(n, _)| *n == format!("rx-{base}")), "rx-{base} used in {:?} is not in data/icons", file.path());
                }
            }
        }
    }
}
