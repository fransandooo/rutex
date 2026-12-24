//! File operations and navigation.

use super::*;

impl ProjectWindow {
    pub(super) fn refresh_files(self: &Rc<Self>) {
        let before = self.project.borrow().files.clone();
        self.project.borrow_mut().rescan();
        self.tree.refresh();
        if self.project.borrow().files != before {
            self.refresh_index();
        }
    }

    /// Abre un archivo del árbol: los de texto en el editor y el resto (imágenes,
    /// PDF…) con la aplicación del sistema.
    pub(super) fn open_path(self: &Rc<Self>, rel: &Path) {
        let abs = self.project.borrow().root.join(rel);
        if crate::project::is_text(&abs) {
            self.open_file(rel);
        } else {
            gtk::FileLauncher::new(Some(&gio::File::for_path(abs))).launch(Some(&self.window), gio::Cancellable::NONE, |_| {});
        }
    }

    /// Diálogo con un campo de texto. `on_ok` recibe el texto ya validado como
    /// ruta relativa segura (sin `..` ni `/` inicial).
    pub(super) fn ask_path(self: &Rc<Self>, heading: &str, body: &str, initial: &str, ok_label: &str, on_ok: impl Fn(&Rc<Self>, PathBuf) + 'static) {
        let entry = gtk::Entry::builder().text(initial).activates_default(true).build();
        let dialog = adw::AlertDialog::builder()
            .heading(heading)
            .body(body)
            .extra_child(&entry)
            .default_response("ok")
            .close_response("cancel")
            .build();
        dialog.add_responses(&[("cancel", tr("Cancel")), ("ok", ok_label)]);
        dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
        let weak = Rc::downgrade(self);
        let input = entry.clone();
        dialog.connect_response(Some("ok"), move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let text = input.text().trim().trim_matches('/').to_string();
            if text.is_empty() || text.split('/').any(|c| c == ".." || c.is_empty()) {
                this.toast(tr("Invalid name"));
                return;
            }
            on_ok(&this, PathBuf::from(text));
        });
        dialog.present(Some(&self.window));
        entry.grab_focus();
        entry.set_position(-1);
    }

    pub(super) fn new_file_dialog(self: &Rc<Self>, dir: &Path) {
        let initial = if dir.as_os_str().is_empty() { String::new() } else { format!("{}/", dir.display()) };
        self.ask_path(tr("New file"), tr("Path inside the project. Without an extension it will be .tex."), &initial, tr("Create"), |this, mut rel| {
            if rel.extension().is_none() {
                rel.set_extension("tex");
            }
            let abs = this.project.borrow().root.join(&rel);
            if !abs.exists() {
                let created = abs.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::write(&abs, ""));
                if let Err(e) = created {
                    this.toast(&trf("Could not create it: {}", &[&e]));
                    return;
                }
                if crate::project::has_ext(&rel, "tex") {
                    this.toast(&trf("Include it with \\input{{}}", &[&rel.with_extension("").display()]));
                }
            }
            this.refresh_files();
            this.open_file(&rel);
        });
    }

    pub(super) fn new_folder_dialog(self: &Rc<Self>, dir: &Path) {
        let initial = if dir.as_os_str().is_empty() { String::new() } else { format!("{}/", dir.display()) };
        self.ask_path(tr("New folder"), tr("Path inside the project"), &initial, tr("Create"), |this, rel| {
            let abs = this.project.borrow().root.join(&rel);
            if let Err(e) = fs::create_dir_all(&abs) {
                this.toast(&trf("Could not create it: {}", &[&e]));
                return;
            }
            this.refresh_files();
            this.tree.select(&rel);
        });
    }

    pub(super) fn rename_dialog(self: &Rc<Self>, rel: &Path) {
        let from = rel.to_path_buf();
        let body = trf("New name or path for “{}”", &[&rel.display()]);
        self.ask_path(tr("Rename"), &body, &rel.display().to_string(), tr("Rename"), move |this, to| {
            if to == from {
                return;
            }
            let root = this.project.borrow().root.clone();
            if root.join(&to).exists() {
                this.toast(&trf("{} already exists", &[&to.display()]));
                return;
            }
            let moved = to.parent().map_or(Ok(()), |p| fs::create_dir_all(root.join(p))).and_then(|_| fs::rename(root.join(&from), root.join(&to)));
            if let Err(e) = moved {
                this.toast(&trf("Could not rename: {}", &[&e]));
                return;
            }
            this.editor.rename(&from, &to);
            let main = this.project.borrow().main.clone();
            if let Ok(rest) = main.strip_prefix(&from) {
                let new_main = if rest.as_os_str().is_empty() { to.clone() } else { to.join(rest) };
                this.set_main(&new_main);
            }
            this.refresh_files();
        });
    }

    pub(super) fn trash_dialog(self: &Rc<Self>, rel: &Path) {
        let dialog = adw::AlertDialog::builder()
            .heading(tr("Move to trash?"))
            .body(trf("“{}” will be moved to the trash. You can restore it from your file manager.", &[&rel.display()]))
            .default_response("cancel")
            .close_response("cancel")
            .build();
        dialog.add_responses(&[("cancel", tr("Cancel")), ("trash", tr("Move to trash"))]);
        dialog.set_response_appearance("trash", adw::ResponseAppearance::Destructive);
        let weak = Rc::downgrade(self);
        let rel = rel.to_path_buf();
        dialog.connect_response(Some("trash"), move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let abs = this.project.borrow().root.join(&rel);
            match gio::File::for_path(&abs).trash(gio::Cancellable::NONE) {
                Ok(()) => {
                    this.editor.forget(&rel);
                    this.refresh_files();
                    if this.project.borrow().main.starts_with(&rel) {
                        this.toast(tr("You removed the main file: pick another with right click → Use as main file"));
                    }
                }
                Err(e) => this.toast(&trf("Could not move it to the trash: {}", &[&e])),
            }
        });
        dialog.present(Some(&self.window));
    }

    pub(super) fn set_main(self: &Rc<Self>, rel: &Path) {
        let rel = rel.to_path_buf();
        if !crate::project::has_ext(&rel, "tex") {
            self.toast(tr("The main file must be a .tex file"));
            return;
        }
        let root = {
            let mut p = self.project.borrow_mut();
            p.main = rel.clone();
            p.root.clone()
        };
        config::update(|c| c.set_main(root, rel.clone()));
        self.editor.set_main(&rel);
        self.pdf_mtime.set(None);
        self.tree.set_main(rel.clone());
        self.toast(&trf("Main file: {}", &[&rel.display()]));
        self.compile();
    }

    pub(super) fn palette(self: &Rc<Self>, mode: palette::Mode) {
        let window = self.window.clone();
        let app = self.app.clone();
        let source = palette::Source {
            files: self.project.borrow().files.clone(),
            sections: self.data.borrow().index.outline.clone(),
            enabled: Box::new(move |action| match action.split_once('.') {
                Some(("win", name)) => window.lookup_action(name).is_some_and(|a| a.is_enabled()),
                Some(("app", name)) => app.lookup_action(name).is_some_and(|a| a.is_enabled()),
                _ => true,
            }),
        };
        let weak = Rc::downgrade(self);
        palette::show(&self.window, mode, source, move |target| {
            let Some(this) = weak.upgrade() else { return };
            match target {
                palette::Target::File(rel) => this.open_path(&rel),
                palette::Target::Section(rel, line) => this.goto(&rel, line),
                palette::Target::Line(line) => {
                    if let Some(rel) = this.editor.current() {
                        this.goto(&rel, line);
                    }
                }
                palette::Target::Command(action) => {
                    this.editor.focus();
                    let _ = WidgetExt::activate_action(&this.window, action, None);
                }
            }
        });
    }

    pub(super) fn goto_page_dialog(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.ask_number(tr("Go to page"), tr("Page number"), move |n| {
            if let Some(this) = weak.upgrade() {
                this.pdf.goto_page(n as usize);
            }
        });
    }

    pub(super) fn goto_line_dialog(self: &Rc<Self>) {
        let Some(rel) = self.editor.current() else { return };
        let weak = Rc::downgrade(self);
        self.ask_number(tr("Go to line"), tr("Line number"), move |n| {
            if let Some(this) = weak.upgrade() {
                this.goto(&rel, n);
            }
        });
    }

    fn ask_number(&self, heading: &str, hint: &str, on_ok: impl Fn(u32) + 'static) {
        let entry = gtk::Entry::builder().input_purpose(gtk::InputPurpose::Digits).activates_default(true).placeholder_text(hint).build();
        let dialog = adw::AlertDialog::builder().heading(heading).extra_child(&entry).default_response("go").close_response("cancel").build();
        dialog.add_responses(&[("cancel", tr("Cancel")), ("go", tr("Go"))]);
        dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
        let input = entry.clone();
        dialog.connect_response(Some("go"), move |_, _| {
            if let Ok(n) = input.text().trim().parse::<u32>() {
                on_ok(n.max(1));
            }
        });
        dialog.present(Some(&self.window));
        entry.grab_focus();
    }
}
