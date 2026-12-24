//! Every action of the app in one place: its name, icon, shortcut and words to
//! find it by. Menus, the command palette, the keyboard shortcuts window and
//! the accelerators are all built from this table, so they cannot disagree.

use gtk::gdk;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Project,
    Edit,
    Insert,
    Build,
    View,
    Pdf,
    App,
}

impl Group {
    pub const ALL: [Group; 7] = [Group::Project, Group::Edit, Group::Insert, Group::Build, Group::View, Group::Pdf, Group::App];

    pub fn title(self) -> &'static str {
        match self {
            Group::Project => "Project",
            Group::Edit => "Editing",
            Group::Insert => "Insert",
            Group::Build => "Build",
            Group::View => "View",
            Group::Pdf => "PDF",
            Group::App => "Application",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Command {
    /// GAction name with its prefix, e.g. `win.check`.
    pub action: &'static str,
    /// In English; shown through `tr`.
    pub label: &'static str,
    pub icon: &'static str,
    pub group: Group,
    pub keys: &'static [&'static str],
    /// The editor handles the key itself: listed, but not registered.
    pub local: bool,
    /// More words the palette finds it by, in English and Spanish.
    pub words: &'static str,
}

const fn c(action: &'static str, label: &'static str, icon: &'static str, group: Group, keys: &'static [&'static str], words: &'static str) -> Command {
    Command { action, label, icon, group, keys, local: false, words }
}

/// A key the text view handles (see keys.rs); the action does the same.
const fn e(action: &'static str, label: &'static str, icon: &'static str, keys: &'static [&'static str], words: &'static str) -> Command {
    Command { action, label, icon, group: Group::Edit, keys, local: true, words }
}

use Group::*;

pub const ALL: &[Command] = &[
    // --- Project ---
    c("win.new-file", "New file…", "rx-file-new-symbolic", Project, &["<Ctrl>n"], "create archivo crear"),
    c("app.new-project", "New project…", "rx-template-symbolic", Project, &["<Ctrl><Shift>n"], "template plantilla proyecto"),
    c("win.open", "Open project…", "rx-folder-open-symbolic", Project, &["<Ctrl>o"], "folder carpeta abrir"),
    c("app.new-window", "New window", "rx-window-symbolic", Project, &["<Ctrl><Alt>n"], "ventana"),
    c("app.open-demo", "Open the demo", "rx-demo-symbolic", Project, &[], "example ejemplo"),
    c("win.set-main", "Use this file as main", "rx-star-symbolic", Project, &[], "principal root"),
    c("win.reveal", "Show in file manager", "rx-folder-symbolic", Project, &[], "folder carpeta gestor"),
    c("win.history", "Version history…", "rx-history-symbolic", Project, &["<Ctrl><Shift>h"], "versions restore historial restaurar"),
    c("win.save-version", "Save a version…", "rx-bookmark-symbolic", Project, &["<Ctrl><Shift>s"], "snapshot commit guardar"),
    c("win.export-zip", "Project as .zip…", "rx-zip-symbolic", Project, &[], "export overleaf arxiv sources comprimir exportar"),
    c("win.phone", "Read on the phone…", "rx-phone-symbolic", Project, &[], "mobile qr tablet wifi movil telefono"),
    c("win.sync", "Sync with Git", "rx-sync-symbolic", Project, &[], "push pull commit github overleaf sincronizar"),
    // --- Editing ---
    c("win.save", "Save and compile", "rx-save-symbolic", Edit, &["<Ctrl>s"], "guardar"),
    e("win.undo", "Undo", "rx-undo-symbolic", &["<Ctrl>z"], "deshacer"),
    e("win.redo", "Redo", "rx-redo-symbolic", &["<Ctrl><Shift>z"], "rehacer"),
    c("win.find", "Find", "rx-search-symbolic", Edit, &["<Ctrl>f"], "search buscar"),
    c("win.replace", "Find and replace", "rx-replace-symbolic", Edit, &["<Ctrl>h"], "substitute reemplazar sustituir"),
    c("win.find-in-project", "Find in project", "rx-files-symbolic", Edit, &["<Ctrl><Shift>f"], "search grep buscar todo"),
    c("win.palette", "Command palette", "rx-command-symbolic", Edit, &["<Ctrl>k", "<Ctrl><Shift>p"], "actions comandos acciones"),
    c("win.quick-open", "Go to file…", "rx-file-symbolic", Edit, &["<Ctrl>p"], "open quick abrir archivo ir"),
    c("win.goto-section", "Go to section…", "rx-outline-symbolic", Edit, &["<Ctrl>r"], "chapter heading capitulo seccion ir"),
    c("win.goto-line", "Go to line…", "rx-goto-symbolic", Edit, &["<Ctrl>g"], "number linea ir"),
    e("win.comment", "Comment or uncomment", "rx-comment-symbolic", &["<Ctrl>slash"], "comentar"),
    e("win.bold", "Bold", "rx-bold-symbolic", &["<Ctrl>b"], "textbf negrita"),
    e("win.italic", "Italic", "rx-italic-symbolic", &["<Ctrl>i"], "textit cursiva emph"),
    e("win.duplicate", "Duplicate line", "rx-copy-symbolic", &["<Ctrl>d"], "duplicar"),
    e("win.delete-line", "Delete line", "rx-trash-symbolic", &["<Ctrl><Shift>k"], "borrar eliminar"),
    e("win.move-line-up", "Move line up", "rx-up-symbolic", &["<Alt>Up"], "mover subir"),
    e("win.move-line-down", "Move line down", "rx-down-symbolic", &["<Alt>Down"], "mover bajar"),
    e("win.suggest", "Show suggestions", "rx-lightning-symbolic", &["<Ctrl>space"], "autocomplete autocompletar sugerencias"),
    c("win.mono", "Code (monospace)", "rx-code-symbolic", Edit, &[], "texttt typewriter codigo"),
    c("win.close-tab", "Close tab", "rx-close-symbolic", Edit, &["<Ctrl>w"], "cerrar pestaña"),
    c("win.next-tab", "Next tab", "rx-forward-symbolic", Edit, &["<Ctrl>Tab", "<Ctrl>Page_Down"], "siguiente pestaña"),
    c("win.previous-tab", "Previous tab", "rx-back-symbolic", Edit, &["<Ctrl><Shift>Tab", "<Ctrl>Page_Up"], "anterior pestaña"),
    // --- Insert ---
    c("win.bullets", "Bulleted list", "rx-bullets-symbolic", Insert, &[], "itemize lista viñetas insert"),
    c("win.numbers", "Numbered list", "rx-numbers-symbolic", Insert, &[], "enumerate lista numerada insert"),
    c("win.inline-math", "Formula in the text", "rx-math-symbolic", Insert, &["<Ctrl>m"], "math dollar formula matematicas insert"),
    c("win.equation", "Numbered equation", "rx-equation-symbolic", Insert, &["<Ctrl><Shift>j"], "math display ecuacion insert"),
    c("win.insert-cite", "Citation…", "rx-cite-symbolic", Insert, &["<Ctrl><Shift>c"], "cite bibliography reference cita bibliografia insert"),
    c("win.insert-ref", "Cross-reference…", "rx-ref-symbolic", Insert, &["<Ctrl><Shift>l"], "ref label referencia cruzada etiqueta insert"),
    c("win.insert-link", "Web link", "rx-link-symbolic", Insert, &[], "href url enlace insert"),
    c("win.insert-table", "Table…", "rx-table-symbolic", Insert, &["<Ctrl><Shift>t"], "tabular grid edit tabla editar insert"),
    c("win.insert-note", "Note to self", "rx-notes-symbolic", Insert, &[], "todo comment pendiente nota comentario insert"),
    c("win.insert-image", "Image…", "rx-image-symbolic", Insert, &[], "figure includegraphics picture figura imagen insert"),
    c("win.insert-csv", "Table from CSV…", "rx-file-data-symbolic", Insert, &[], "spreadsheet excel tabla insert"),
    c("win.symbols", "Math symbol…", "rx-sigma-symbolic", Insert, &["<Ctrl><Shift>m"], "greek alpha simbolo matematicas insert"),
    c("win.add-reference", "Reference from DOI or arXiv…", "rx-library-symbolic", Insert, &[], "bibliography cite paper bibliografia cita insert"),
    c("win.zotero-cite", "Citation from Zotero", "rx-cite-symbolic", Insert, &[], "bibliography cite cita insert"),
    // --- Build ---
    c("win.compile", "Compile now", "rx-play-symbolic", Build, &["<Ctrl>Return"], "build run latexmk compilar"),
    c("win.stop", "Stop compiling", "rx-stop-symbolic", Build, &[], "cancel kill parar cancelar detener"),
    c("win.clean", "Compile from scratch", "rx-clean-symbolic", Build, &[], "clean auxiliary aux rebuild limpiar auxiliares cero"),
    c("app.autocompile", "Compile while I write", "rx-lightning-symbolic", Build, &[], "automatic automaticamente"),
    c("win.toggle-issues", "Problems", "rx-warning-symbolic", Build, &["<Ctrl>e"], "errors warnings log output errores avisos salida"),
    c("win.check", "Check before submitting…", "rx-checklist-symbolic", Build, &["<Ctrl><Shift>r"], "review undefined references todo revisar entregar"),
    // --- View ---
    c("win.toggle-sidebar", "Sidebar", "rx-sidebar-symbolic", View, &["F9"], "panel lateral barra"),
    c("win.show-files", "Files", "rx-files-symbolic", View, &["<Ctrl><Shift>e"], "tree archivos arbol"),
    c("win.show-library", "References", "rx-library-symbolic", View, &["<Ctrl><Shift>b"], "bibliography bib library bibliografia citas"),
    c("win.show-notes", "Notes", "rx-checklist-symbolic", View, &[], "todo fixme pending pendientes notas"),
    c("win.show-outline", "Outline", "rx-outline-symbolic", View, &["<Ctrl><Shift>o"], "sections esquema secciones"),
    c("win.layout-split", "Editor and PDF", "rx-split-symbolic", View, &["<Ctrl>1"], "layout columns dividir"),
    c("win.layout-editor", "Editor only", "rx-editor-only-symbolic", View, &["<Ctrl>2"], "layout hide pdf solo ocultar"),
    c("win.layout-pdf", "PDF only", "rx-pdf-only-symbolic", View, &["<Ctrl>3"], "layout hide editor solo ocultar"),
    c("win.focus-mode", "Focus mode", "rx-focus-symbolic", View, &["F8"], "zen distraction writing concentracion escribir"),
    c("app.toolbar", "Formatting toolbar", "rx-bold-symbolic", View, &[], "barra formato herramientas"),
    c("win.fold", "Fold section", "rx-fold-symbolic", View, &["<Alt>minus", "<Alt>KP_Subtract"], "collapse plegar"),
    c("win.unfold", "Unfold section", "rx-unfold-symbolic", View, &["<Alt>plus", "<Alt>equal", "<Alt>KP_Add"], "expand desplegar"),
    c("win.fold-all", "Fold all sections", "rx-fold-symbolic", View, &["<Ctrl><Alt>minus"], "collapse plegar todo"),
    c("win.unfold-all", "Unfold everything", "rx-unfold-symbolic", View, &["<Ctrl><Alt>plus", "<Ctrl><Alt>equal"], "expand desplegar todo"),
    c("app.font-larger", "Larger text", "rx-add-symbolic", View, &["<Ctrl><Alt>Up"], "font size zoom letra grande"),
    c("app.font-smaller", "Smaller text", "rx-remove-symbolic", View, &["<Ctrl><Alt>Down"], "font size zoom letra pequeña"),
    // --- PDF ---
    c("win.forward-sync", "Show the cursor in the PDF", "rx-target-symbolic", Pdf, &["<Ctrl>j"], "synctex jump source saltar"),
    c("win.pdf-fullscreen", "Fullscreen PDF", "rx-fullscreen-symbolic", Pdf, &["F11"], "pantalla completa leer"),
    c("win.pdf-find", "Find in the PDF", "rx-search-symbolic", Pdf, &["<Ctrl><Alt>f"], "search buscar"),
    c("win.pdf-copy", "Copy text from the PDF", "rx-copy-symbolic", Pdf, &[], "copiar texto"),
    c("win.pdf-page", "Go to page…", "rx-goto-symbolic", Pdf, &[], "number pagina ir"),
    c("win.zoom-in", "Zoom in", "rx-add-symbolic", Pdf, &["<Ctrl>plus", "<Ctrl>equal", "<Ctrl>KP_Add"], "acercar"),
    c("win.zoom-out", "Zoom out", "rx-remove-symbolic", Pdf, &["<Ctrl>minus", "<Ctrl>KP_Subtract"], "alejar"),
    c("win.zoom-fit", "Fit width", "rx-fit-width-symbolic", Pdf, &["<Ctrl>0"], "ajustar ancho"),
    c("app.pdf-dark", "Dark PDF", "rx-moon-symbolic", Pdf, &[], "night invert oscuro noche"),
    c("win.export-pdf", "Save the PDF as…", "rx-download-symbolic", Pdf, &[], "export download exportar guardar"),
    c("win.open-pdf", "Open the PDF in another app", "rx-external-symbolic", Pdf, &[], "viewer external visor"),
    c("win.export-docx", "Word document (.docx)…", "rx-word-symbolic", Pdf, &[], "export docx exportar"),
    // --- Application ---
    c("app.spellcheck", "Check spelling", "rx-spelling-symbolic", App, &[], "dictionary ortografia corrector"),
    c("app.vim", "Vim mode", "rx-vim-symbolic", App, &[], "modal"),
    c("app.preferences", "Preferences", "rx-settings-symbolic", App, &["<Ctrl>comma"], "settings options ajustes opciones configuracion"),
    c("app.shortcuts", "Keyboard shortcuts", "rx-keyboard-symbolic", App, &["<Ctrl>question", "<Ctrl><Shift>question"], "keys teclas atajos"),
    c("app.about", "About rutex", "rx-info-symbolic", App, &[], "version license acerca"),
    c("window.close", "Close window", "rx-close-symbolic", App, &["<Ctrl><Shift>w"], "cerrar ventana"),
    c("app.quit", "Quit", "rx-close-symbolic", App, &["<Ctrl>q"], "exit salir"),
];

pub fn find(action: &str) -> Option<&'static Command> {
    ALL.iter().find(|c| c.action == action)
}

/// "Ctrl+Shift+F" for a command's first shortcut.
pub fn key_label(action: &str) -> Option<String> {
    let keys = *find(action)?.keys.first()?;
    let (key, mods) = gtk::accelerator_parse(crate::platform::accel(keys))?;
    Some(accel_text(key, mods))
}

/// GTK writes "Shift+Ctrl+Return"; everybody else, "Ctrl+Shift+Enter".
pub fn accel_text(key: gdk::Key, mods: gdk::ModifierType) -> String {
    use gdk::ModifierType as M;
    let mac = cfg!(target_os = "macos");
    let names = if mac { [(M::ALT_MASK, "⌥"), (M::SHIFT_MASK, "⇧"), (M::CONTROL_MASK, "⌃"), (M::META_MASK, "⌘")].to_vec() } else { [(M::CONTROL_MASK, "Ctrl+"), (M::ALT_MASK, "Alt+"), (M::SHIFT_MASK, "Shift+")].to_vec() };
    let mut out: String = names.iter().filter(|(m, _)| mods.contains(*m)).map(|(_, n)| *n).collect();
    let name = key.name().map(|n| n.to_string()).unwrap_or_default();
    match name.as_str() {
        "Return" => out.push_str(if mac { "↩" } else { "Enter" }),
        "space" => out.push_str(crate::i18n::tr("Space")),
        "Up" => out.push('↑'),
        "Down" => out.push('↓'),
        "Page_Up" => out.push_str("PgUp"),
        "Page_Down" => out.push_str("PgDn"),
        _ => match key.to_unicode().filter(|c| !c.is_control()) {
            Some(c) => out.extend(c.to_uppercase()),
            None => out.push_str(&name),
        },
    }
    out
}

/// Tooltip with the shortcut: "Sidebar (F9)".
pub fn tooltip(action: &str) -> String {
    let Some(cmd) = find(action) else { return String::new() };
    let label = crate::i18n::tr(cmd.label).trim_end_matches('…');
    match key_label(action) {
        Some(k) => format!("{label} ({k})"),
        None => label.to_string(),
    }
}

pub fn set_accels(app: &adw::Application) {
    use gtk::prelude::GtkApplicationExt;
    for cmd in ALL.iter().filter(|c| !c.local && !c.keys.is_empty()) {
        let keys: Vec<String> = cmd.keys.iter().map(|k| crate::platform::accel(k)).collect();
        app.set_accels_for_action(cmd.action, &keys.iter().map(String::as_str).collect::<Vec<_>>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_shortcut_is_used_twice() {
        let mut seen = std::collections::HashMap::new();
        for cmd in ALL {
            for k in cmd.keys {
                if let Some(other) = seen.insert(k.to_lowercase(), cmd.action) {
                    panic!("{k} is used by both {other} and {}", cmd.action);
                }
            }
        }
    }

    #[test]
    fn writes_shortcuts_the_usual_way() {
        use gdk::ModifierType as M;
        if cfg!(target_os = "macos") {
            return;
        }
        assert_eq!(accel_text(gdk::Key::f, M::CONTROL_MASK | M::SHIFT_MASK), "Ctrl+Shift+F");
        assert_eq!(accel_text(gdk::Key::Return, M::CONTROL_MASK), "Ctrl+Enter");
        assert_eq!(accel_text(gdk::Key::comma, M::CONTROL_MASK), "Ctrl+,");
        assert_eq!(accel_text(gdk::Key::F9, M::empty()), "F9");
    }

    #[test]
    fn groups_are_translated() {
        for c in ALL {
            assert!(c.group == Group::Pdf || crate::i18n::lookup(c.group.title(), true) != c.group.title(), "{}", c.group.title());
        }
    }

    #[test]
    fn actions_are_unique_and_translated() {
        let mut seen = std::collections::HashSet::new();
        for cmd in ALL {
            assert!(seen.insert(cmd.action), "{} appears twice", cmd.action);
            assert!(crate::i18n::lookup(cmd.label, true) != cmd.label, "no Spanish for {:?}", cmd.label);
        }
    }
}
