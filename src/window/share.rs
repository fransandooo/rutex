//! Git, Word, PDF and the version history.

use super::*;

impl ProjectWindow {
    /// Shows the Sync button when the project is in a Git repository with a
    /// remote, with what is pending in its tooltip (local only, no network).
    pub(super) fn refresh_sync_status(self: &Rc<Self>) {
        let root = self.project.borrow().root.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let st = gio::spawn_blocking(move || crate::sync::status(&root)).await.ok().flatten();
            let Some(this) = weak.upgrade() else { return };
            let Some(st) = st.filter(|s| s.has_remote) else {
                this.sync_btn.set_visible(false);
                return;
            };
            let mut parts = vec![tr("Sync with Git").to_string()];
            if !st.conflicts.is_empty() {
                parts.push(counted(st.conflicts.len(), "1 file with conflicts to resolve", "{} files with conflicts to resolve"));
            }
            if st.changed > 0 {
                parts.push(counted(st.changed as usize, "1 changed file to send", "{} changed files to send"));
            }
            if st.behind > 0 {
                parts.push(counted(st.behind as usize, "1 update to receive", "{} updates to receive"));
            }
            this.sync_btn.set_tooltip_text(Some(&parts.join("\n")));
            this.sync_btn.set_visible(true);
        });
    }

    /// Commit, receive the others' changes and send yours (see sync.rs).
    pub(super) fn sync(self: &Rc<Self>) {
        self.save();
        let root = self.project.borrow().root.clone();
        if crate::sync::status(&root).is_none() {
            let dialog = adw::AlertDialog::builder()
                .heading(tr("This project is not in Git"))
                .body(tr("To work with others, put the project folder in a Git repository with a remote (for example, create a repository on GitHub and clone it), and open that folder in rutex. Then this button sends and receives changes."))
                .close_response("close")
                .build();
            dialog.add_response("close", tr("Close"));
            dialog.present(Some(&self.window));
            return;
        }
        self.sync_btn.set_sensitive(false);
        self.toast(tr("Syncing…"));
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let message = crate::sync::message();
            let r = root.clone();
            let result = gio::spawn_blocking(move || crate::sync::sync(&r, &message)).await.unwrap_or_else(|_| Err("thread".into()));
            let Some(this) = weak.upgrade() else { return };
            this.sync_btn.set_sensitive(true);
            // Files may have changed on disk: show them and rebuild.
            this.refresh_files();
            if this.editor.reload_external() {
                this.compile();
            }
            this.refresh_sync_status();
            match result {
                Ok(crate::sync::Outcome::Synced { received: 0, sent: 0 }) => this.toast(tr("Already up to date")),
                Ok(crate::sync::Outcome::Synced { received, sent }) => this.toast(&trf("Synced: {} received, {} sent", &[&received, &sent])),
                Ok(crate::sync::Outcome::Conflicts(files)) => {
                    let names: Vec<String> = files.iter().map(|f| f.strip_prefix(&root).unwrap_or(f).display().to_string()).collect();
                    let dialog = adw::AlertDialog::builder()
                        .heading(tr("Someone else changed the same lines"))
                        .body(trf("Both versions are now in {}, between the lines <<<<<<<, ======= and >>>>>>>. Keep the text you want, delete those marker lines, and press Sync again.", &[&names.join(", ")]))
                        .close_response("close")
                        .build();
                    dialog.add_responses(&[("close", tr("Close")), ("open", tr("Show me"))]);
                    dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
                    let (weak, first) = (Rc::downgrade(&this), files.first().cloned());
                    dialog.connect_response(Some("open"), move |_, _| {
                        let (Some(this), Some(file)) = (weak.upgrade(), first.clone()) else { return };
                        let Ok(rel) = file.strip_prefix(this.project.borrow().root.clone()).map(Path::to_path_buf) else { return };
                        let line = fs::read_to_string(&file).ok().and_then(|t| t.lines().position(|l| l.starts_with("<<<<<<< "))).unwrap_or(0);
                        this.goto(&rel, line as u32 + 1);
                    });
                    dialog.present(Some(&this.window));
                }
                Err(e) => {
                    let dialog = adw::AlertDialog::builder().heading(tr("Could not sync")).body(e).close_response("close").build();
                    dialog.add_response("close", tr("Close"));
                    dialog.present(Some(&this.window));
                }
            }
        });
    }

    /// Word copy of the document for people who review in Word (see export.rs).
    pub(super) fn export_docx(self: &Rc<Self>) {
        let Some(pandoc) = crate::export::find_pandoc() else {
            let hint = crate::export::install_hint();
            let dialog = adw::AlertDialog::builder()
                .heading(tr("Exporting to Word needs pandoc"))
                .body(trf("pandoc is a free document converter. Install it with:\n\n{}\n\nand try again.", &[&hint]))
                .close_response("close")
                .build();
            dialog.add_responses(&[("close", tr("Close")), ("copy", tr("Copy command"))]);
            let window = self.window.clone();
            dialog.connect_response(Some("copy"), move |_, _| window.clipboard().set_text(hint));
            dialog.present(Some(&self.window));
            return;
        };
        self.save();
        let p = self.project.borrow().clone();
        let stem = p.main.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let chooser = gtk::FileDialog::builder()
            .title(tr("Export to Word"))
            .initial_name(format!("{stem}.docx"))
            .initial_folder(&gio::File::for_path(&p.root))
            .modal(true)
            .build();
        let weak = Rc::downgrade(self);
        chooser.save(Some(&self.window), gio::Cancellable::NONE, move |res| {
            let (Some(this), Ok(file)) = (weak.upgrade(), res) else { return };
            let Some(out) = file.path() else { return };
            this.toast(tr("Exporting to Word…"));
            let weak = Rc::downgrade(&this);
            glib::spawn_future_local(async move {
                let target = out.clone();
                let result = gio::spawn_blocking(move || {
                    crate::export::export(&crate::export::Export { pandoc: &pandoc, root: &p.root, main: &p.main, build_dir: &p.build_dir, out: &target })
                })
                .await
                .unwrap_or_else(|_| Err("thread".into()));
                let Some(this) = weak.upgrade() else { return };
                let open = {
                    let (window, out) = (this.window.clone(), out.clone());
                    move || gtk::FileLauncher::new(Some(&gio::File::for_path(&out))).launch(Some(&window), gio::Cancellable::NONE, |_| {})
                };
                let name = out.file_name().unwrap_or_default().to_string_lossy().into_owned();
                match result {
                    Ok(notes) if notes.is_empty() => {
                        let toast = adw::Toast::builder().title(glib::markup_escape_text(&trf("Exported {}", &[&name]))).button_label(tr("Open")).timeout(6).build();
                        toast.connect_button_clicked(move |_| open());
                        this.toasts.add_toast(toast);
                    }
                    Ok(notes) => {
                        let body = format!("{}\n\n• {}", tr("Word cannot show everything LaTeX does. Worth a look:"), notes.join("\n• "));
                        let dialog = adw::AlertDialog::builder().heading(trf("Exported {}", &[&name])).body(body).close_response("close").build();
                        dialog.add_responses(&[("close", tr("Close")), ("open", tr("Open"))]);
                        dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
                        dialog.connect_response(Some("open"), move |_, _| open());
                        dialog.present(Some(&this.window));
                    }
                    Err(e) => {
                        let dialog = adw::AlertDialog::builder().heading(tr("Could not export to Word")).body(e).close_response("close").build();
                        dialog.add_response("close", tr("Close"));
                        dialog.present(Some(&this.window));
                    }
                }
            });
        });
    }

    /// Asks where to save a file made from the project, starting in its folder.
    fn ask_where(self: &Rc<Self>, title: &'static str, name: String, done: impl Fn(&Rc<Self>, PathBuf) + 'static) {
        let root = self.project.borrow().root.clone();
        let chooser = gtk::FileDialog::builder().title(title).initial_name(name).initial_folder(&gio::File::for_path(&root)).modal(true).build();
        let weak = Rc::downgrade(self);
        chooser.save(Some(&self.window), gio::Cancellable::NONE, move |res| {
            if let (Some(this), Some(out)) = (weak.upgrade(), res.ok().and_then(|f| f.path())) {
                done(&this, out);
            }
        });
    }

    fn toast_saved(&self, out: &Path) {
        let name = out.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let toast = adw::Toast::builder().title(glib::markup_escape_text(&trf("Exported {}", &[&name]))).button_label(tr("Show")).timeout(6).build();
        let (window, out) = (self.window.clone(), out.to_path_buf());
        toast.connect_button_clicked(move |_| {
            gtk::FileLauncher::new(Some(&gio::File::for_path(&out))).open_containing_folder(Some(&window), gio::Cancellable::NONE, |_| {});
        });
        self.toasts.add_toast(toast);
    }

    pub(super) fn export_pdf(self: &Rc<Self>) {
        let src = self.project.borrow().pdf_path();
        if !src.exists() {
            self.toast(tr("There is no PDF yet"));
            return;
        }
        let name = src.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.ask_where(tr("Save the PDF"), name, move |this, out| match fs::copy(&src, &out) {
            Ok(_) => this.toast_saved(&out),
            Err(e) => this.toast(&trf("Could not export: {}", &[&e])),
        });
    }

    /// The sources in a .zip: for arXiv, a journal, Overleaf or a colleague.
    pub(super) fn export_zip(self: &Rc<Self>) {
        self.save();
        let project = self.project.borrow().clone();
        self.ask_where(tr("Export the project"), format!("{}.zip", project.name()), move |this, out| {
            let (project, weak) = (project.clone(), Rc::downgrade(this));
            glib::spawn_future_local(async move {
                let target = out.clone();
                let result = gio::spawn_blocking(move || crate::zip::export(&project, &target).map_err(|e| e.to_string())).await.unwrap_or_else(|_| Err("thread".into()));
                let Some(this) = weak.upgrade() else { return };
                match result {
                    Ok(_) => this.toast_saved(&out),
                    Err(e) => this.toast(&trf("Could not export: {}", &[&e])),
                }
            });
        });
    }

    pub(super) fn open_pdf_external(&self) {
        let path = self.project.borrow().pdf_path();
        if !path.exists() {
            self.toast(tr("There is no PDF yet"));
            return;
        }
        gtk::FileLauncher::new(Some(&gio::File::for_path(path))).launch(Some(&self.window), gio::Cancellable::NONE, |_| {});
    }

    /// Automatic version after a good build, at most every 5 minutes.
    pub(super) fn auto_snapshot(self: &Rc<Self>) {
        let Some(h) = self.history.clone() else { return };
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let _ = gio::spawn_blocking(move || {
                if h.age_of_last().is_none_or(|age| age >= 300) {
                    let _ = h.snapshot(None);
                }
            })
            .await;
            // A new project gets its first baseline from its first version.
            if let Some(this) = weak.upgrade()
                && this.baseline.borrow().is_none()
            {
                this.refresh_baseline();
            }
        });
    }

    /// Picks the baseline (newest named version, or newest) and reloads the bars.
    pub(super) fn refresh_baseline(self: &Rc<Self>) {
        let Some(h) = self.history.clone() else { return };
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let id = gio::spawn_blocking(move || h.baseline()).await.ok().flatten();
            let Some(this) = weak.upgrade() else { return };
            *this.baseline.borrow_mut() = id;
            for rel in this.editor.open_files() {
                this.load_baseline_for(&rel);
            }
        });
    }

    pub(super) fn load_baseline_for(self: &Rc<Self>, rel: &Path) {
        let (Some(h), Some(id)) = (self.history.clone(), self.baseline.borrow().clone()) else { return };
        let rel = rel.to_path_buf();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let r = rel.clone();
            // A file that did not exist in the baseline is all new.
            let text = gio::spawn_blocking(move || h.file_at(&id, &r).unwrap_or_default()).await.ok();
            if let Some(this) = weak.upgrade() {
                this.editor.set_baseline(&rel, text);
            }
        });
    }

    pub(super) fn show_history(self: &Rc<Self>) {
        let Some(h) = self.history.clone() else {
            self.toast(tr("Install git to use the version history"));
            return;
        };
        self.save();
        let weak = Rc::downgrade(self);
        let compared = Rc::downgrade(self);
        let on_compare = move |id, name| {
            if let Some(this) = compared.upgrade() {
                this.show_changes(id, name);
            }
        };
        crate::historyview::show(&self.window, h, move || {
            let Some(this) = weak.upgrade() else { return };
            this.editor.reload_external();
            this.editor.forget_missing();
            this.refresh_files();
            this.compile();
            this.toast(tr("Version restored. Your previous state is saved in the history."));
            this.refresh_baseline();
        }, on_compare);
    }

    /// Builds the PDF with the changes since a version and opens it in a window.
    fn show_changes(self: &Rc<Self>, id: String, name: String) {
        let Some(h) = self.history.clone() else { return };
        // One at a time: they share a folder.
        if self.comparing.replace(true) {
            self.toast(tr("Another comparison is being prepared"));
            return;
        }
        let project = self.project.borrow().clone();
        let working = adw::Toast::builder().title(tr("Preparing the PDF with the changes…")).timeout(0).build();
        self.toasts.add_toast(working.clone());
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || crate::changes::build(&project, &h, &id)).await.unwrap_or_else(|_| Err("thread".into()));
            working.dismiss();
            let Some(this) = weak.upgrade() else { return };
            this.comparing.set(false);
            match result {
                Ok(pdf) => this.changes_window(pdf, &name),
                Err(e) => {
                    let dialog = adw::AlertDialog::builder().heading(tr("Could not compare the versions")).body(e).close_response("close").build();
                    dialog.add_response("close", tr("Close"));
                    dialog.present(Some(&this.window));
                }
            }
        });
    }

    /// The PDF with the changes, in a window with the viewer's own controls.
    fn changes_window(&self, pdf: PathBuf, name: &str) {
        let view = PdfView::new();
        view.load(pdf.clone());
        // The next comparison replaces the file: this window keeps its own.
        let data = Rc::new(fs::read(&pdf).unwrap_or_default());
        let header = adw::HeaderBar::builder().title_widget(&adw::WindowTitle::new(&trf("Changes since {}", &[&name]), tr("New text in blue, deleted text in red"))).build();
        let save = gtk::Button::builder().icon_name("rx-download-symbolic").tooltip_text(tr("Save the PDF")).build();
        header.pack_end(&save);
        let content = adw::ToolbarView::builder().content(&view.widget).build();
        content.add_top_bar(&header);
        let window = adw::Window::builder().title(tr("Changes")).default_width(860).default_height(900).content(&content).build();
        let stem = self.project.borrow().main.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let w = window.downgrade();
        save.connect_clicked(move |_| {
            let (data, parent) = (data.clone(), w.clone());
            let chooser = gtk::FileDialog::builder().title(tr("Save the PDF")).initial_name(format!("{stem}-{}.pdf", tr("changes"))).modal(true).build();
            chooser.save(w.upgrade().as_ref(), gio::Cancellable::NONE, move |res| {
                let Some(out) = res.ok().and_then(|f| f.path()) else { return };
                if let Err(e) = fs::write(&out, data.as_slice()) {
                    let dialog = adw::AlertDialog::builder().heading(tr("Could not save the PDF")).body(e.to_string()).close_response("close").build();
                    dialog.add_response("close", tr("Close"));
                    dialog.present(parent.upgrade().as_ref());
                }
            });
        });
        let actions = gio::SimpleActionGroup::new();
        let add = |name: &str, run: Box<dyn Fn(&PdfView, &adw::Window)>| {
            let action = gio::SimpleAction::new(name, None);
            let (v, w) = (Rc::downgrade(&view), window.downgrade());
            action.connect_activate(move |_, _| {
                if let (Some(v), Some(w)) = (v.upgrade(), w.upgrade()) {
                    run(&v, &w);
                }
            });
            actions.add_action(&action);
        };
        add("pdf-find", Box::new(|v, _| v.find()));
        let v = Rc::downgrade(&view);
        add("pdf-page", Box::new(move |_, w| {
            let v = v.clone();
            super::files::ask_number(w, tr("Go to page"), tr("Page number"), move |n| {
                if let Some(v) = v.upgrade() {
                    v.goto_page(n as usize);
                }
            });
        }));
        window.insert_action_group("win", Some(&actions));
        let (v, app) = (Rc::downgrade(&view), self.app.clone());
        view.connect_dark_toggled(move |on| {
            config::update(|c| c.pdf_dark = on);
            apply_change(&app, Change::PdfDark);
            if let Some(v) = v.upgrade() {
                v.refresh_colors();
            }
        });
        let w = window.downgrade();
        view.connect_fullscreen(move |()| {
            if let Some(w) = w.upgrade() {
                w.set_fullscreened(!w.is_fullscreen());
            }
        });
        let v = Rc::downgrade(&view);
        window.connect_fullscreened_notify(move |w| {
            if let Some(v) = v.upgrade() {
                v.set_fullscreen_button(w.is_fullscreen());
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(|k, key, _, _| {
            let window = k.widget().and_downcast::<adw::Window>().filter(|w| key == gtk::gdk::Key::Escape && w.is_fullscreen());
            window.map_or(glib::Propagation::Proceed, |w| {
                w.unfullscreen();
                glib::Propagation::Stop
            })
        });
        window.add_controller(keys);
        // The view lives as long as its window.
        let keep = RefCell::new(Some(view));
        window.connect_close_request(move |_| {
            keep.take();
            glib::Propagation::Proceed
        });
        window.present();
    }

    pub(super) fn save_version(self: &Rc<Self>) {
        let Some(h) = self.history.clone() else {
            self.toast(tr("Install git to use the version history"));
            return;
        };
        self.save();
        let weak = Rc::downgrade(self);
        crate::historyview::ask_name(&self.window, move |name| {
            let h = h.clone();
            let weak = weak.clone();
            glib::spawn_future_local(async move {
                let saved = gio::spawn_blocking(move || h.snapshot(Some(&name))).await;
                if let (Some(this), Ok(Ok(_))) = (weak.upgrade(), saved) {
                    this.toast(tr("Version saved"));
                    this.refresh_baseline();
                }
            });
        });
    }
}
