//! Compiling, its results and the word count.

use super::*;

impl ProjectWindow {
    pub(super) fn schedule_autosave(self: &Rc<Self>) {
        if let Some(id) = self.autosave.borrow_mut().take() {
            id.remove();
        }
        let weak = Rc::downgrade(self);
        let cfg = config::get();
        let id = glib::timeout_add_local_once(Duration::from_millis(cfg.compile_delay_ms as u64), move || {
            if let Some(this) = weak.upgrade() {
                this.autosave.borrow_mut().take();
                if cfg.autocompile {
                    this.save_and_compile();
                } else {
                    this.save();
                    this.refresh_index();
                }
            }
        });
        *self.autosave.borrow_mut() = Some(id);
    }

    pub(super) fn save(&self) {
        for msg in self.editor.save_all() {
            self.toast(&msg);
        }
    }

    pub(super) fn save_and_compile(self: &Rc<Self>) {
        if let Some(id) = self.autosave.borrow_mut().take() {
            id.remove();
        }
        self.save();
        self.compile();
        self.refresh_index();
    }

    /// Si ya hay una compilación en marcha no se interrumpe (matar pdflatex a
    /// medias deja .aux corruptos): se encola una más para cuando termine.
    pub(super) fn compile(self: &Rc<Self>) {
        if latex::working() || !crate::tex::available() {
            // The bar at the bottom says the rest; it compiles when there is one.
            self.set_status(Status::Warning, if latex::working() { tr("Waiting for LaTeX") } else { tr("No LaTeX") });
            return;
        }
        {
            let mut st = self.compile.borrow_mut();
            if st.running {
                st.pending = true;
                return;
            }
            st.running = true;
        }
        let project = self.project.borrow().clone();
        // latexmk doesn't repeat a build that failed if the document is the same,
        // though the package it lacked may have been installed.
        let force = self.force_build.take() || self.missing_banner.is_revealed();
        match compiler::spawn(&project, force) {
            Ok(running) => {
                self.compile.borrow_mut().pid = Some(running.pid);
                self.set_status(Status::Busy, tr("Compiling…"));
                self.engine_label.set_label(running.engine.label());
                let weak = Rc::downgrade(self);
                glib::spawn_future_local(async move {
                    let outcome = running.wait().await;
                    if let Some(this) = weak.upgrade() {
                        this.finish_compile(outcome);
                    }
                });
            }
            Err(e) => {
                self.compile.replace(CompileState::default());
                self.set_status(Status::Error, tr("Build failed"));
                self.output.buffer().set_text(&trf("Could not run latexmk: {}", &[&e]));
                self.issues_view.set_visible_child_name("output");
                self.issues_btn.set_active(true);
            }
        }
    }

    pub(super) fn finish_compile(self: &Rc<Self>, outcome: Outcome) {
        let (pending, stopped) = {
            let mut st = self.compile.borrow_mut();
            let state = (st.pending, st.stopped);
            *st = CompileState::default();
            state
        };
        if stopped {
            self.set_status(Status::Warning, tr("Stopped"));
            return;
        }

        let project = self.project.borrow().clone();
        let shown: Vec<ShownIssue> = outcome
            .issues
            .into_iter()
            .map(|i| ShownIssue {
                severity: i.severity,
                file: i.file.as_deref().and_then(|f| project.relativize(f)).filter(|f| project.root.join(f).is_file()),
                line: i.line,
                message: i.message,
            })
            .collect();
        let (badboxes, shown): (Vec<ShownIssue>, Vec<ShownIssue>) = shown.into_iter().partition(|i| i.severity == Severity::Badbox);
        *self.badboxes.borrow_mut() = badboxes;
        let errors = shown.iter().filter(|i| i.severity == Severity::Error).count();
        let warnings = shown.len() - errors;
        self.fill_issues(&shown);
        let mut marks: HashMap<PathBuf, Vec<(u32, bool, String)>> = HashMap::new();
        for i in &shown {
            if let (Some(f), Some(l)) = (&i.file, i.line) {
                marks.entry(f.clone()).or_default().push((l, i.severity == Severity::Error, i.message.clone()));
            }
        }
        self.editor.set_issues(marks);
        if outcome.pdf.is_some() {
            self.update_word_count();
            if errors == 0 {
                self.auto_snapshot();
            }
        }
        let adding = if crate::tex::is_own() {
            let messages = shown.iter().filter(|i| i.severity == Severity::Error).map(|i| i.message.as_str());
            let said: Vec<&str> = if outcome.ok { Vec::new() } else { messages.chain([outcome.output.as_str()]).collect() };
            self.add_missing_packages(&said.join("\n"))
        } else {
            self.suggest_packages(&shown);
            false
        };
        *self.issues.borrow_mut() = shown;
        self.output.buffer().set_text(&outcome.output);

        let secs = crate::i18n::decimal(outcome.elapsed.as_secs_f64());
        match (errors, warnings) {
            _ if adding => {}
            (0, _) if !outcome.ok && outcome.pdf.is_none() => self.set_status(Status::Error, tr("Build failed")),
            (0, 0) => self.set_status(Status::Ok, &format!("{secs} s")),
            (0, w) => self.set_status(Status::Warning, &if w == 1 { tr("1 warning").to_string() } else { trf("{} warnings", &[&w]) }),
            (1, _) => self.set_status(Status::Error, tr("1 error")),
            (e, _) => self.set_status(Status::Error, &trf("{} errors", &[&e])),
        }

        if let Some((path, mtime)) = outcome.pdf {
            if self.pdf_mtime.get() != Some(mtime) {
                self.pdf_mtime.set(Some(mtime));
                self.pdf.load(path);
                self.update_phone();
            }
        } else if errors == 0 && !adding {
            // Fallo antes de llegar a TeX (paquete de sistema que falta, biber…).
            self.issues_view.set_visible_child_name("output");
            self.issues_btn.set_active(true);
        }

        if pending && !adding {
            self.compile();
        }
    }

    pub(super) fn update_word_count(self: &Rc<Self>) {
        let p = self.project.borrow().clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let words = compiler::word_count(p.root, p.main).await;
            if let (Some(this), Some(wc)) = (weak.upgrade(), words) {
                *this.word_count.borrow_mut() = Some(wc);
                this.show_word_count();
            }
        });
    }

    pub(super) fn word_goal(&self) -> u64 {
        config::get().goal_for(&self.project.borrow().root)
    }

    /// Status bar label ("877 / 15,000 words") and the per-chapter popover.
    pub(super) fn show_word_count(self: &Rc<Self>) {
        let Some(wc) = self.word_count.borrow().clone() else { return };
        let goal = self.word_goal();
        self.words_label.set_label(&if goal > 0 {
            trf("{} / {} words", &[&thousands(wc.total), &thousands(goal)])
        } else {
            words(wc.total)
        });

        let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_start(6).margin_end(6).margin_top(6).margin_bottom(6).width_request(320).build();
        body.append(&gtk::Label::builder().label(tr("Words")).xalign(0.0).css_classes(["heading"]).build());
        if goal > 0 {
            let fraction = (wc.total as f64 / goal as f64).min(1.0);
            body.append(&gtk::ProgressBar::builder().fraction(fraction).build());
            body.append(&gtk::Label::builder().label(trf("{} of {} ({}%)", &[&thousands(wc.total), &thousands(goal), &((fraction * 100.0).round() as u32)])).xalign(0.0).css_classes(["dim-label", "caption"]).build());
        }
        let max = wc.files.iter().map(|f| f.1).max().unwrap_or(1).max(1);
        let grid = gtk::Grid::builder().column_spacing(10).row_spacing(4).margin_top(4).build();
        for (i, (file, n)) in wc.files.iter().enumerate() {
            let name = Path::new(file).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            grid.attach(&gtk::Label::builder().label(&name).xalign(0.0).tooltip_text(file).ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(22).build(), 0, i as i32, 1, 1);
            grid.attach(&gtk::LevelBar::builder().value(*n as f64 / max as f64).hexpand(true).valign(gtk::Align::Center).css_classes(["words-bar"]).build(), 1, i as i32, 1, 1);
            grid.attach(&gtk::Label::builder().label(thousands(*n)).xalign(1.0).css_classes(["numeric"]).build(), 2, i as i32, 1, 1);
        }
        body.append(&grid);

        let goal_spin = gtk::SpinButton::with_range(0.0, 500_000.0, 500.0);
        goal_spin.set_value(goal as f64);
        goal_spin.set_tooltip_text(Some(tr("0 = no goal")));
        let goal_row = gtk::Box::builder().spacing(8).margin_top(6).build();
        goal_row.append(&gtk::Label::builder().label(tr("Goal")).xalign(0.0).hexpand(true).build());
        goal_row.append(&goal_spin);
        body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        body.append(&goal_row);
        let weak = Rc::downgrade(self);
        goal_spin.connect_value_changed(move |s| {
            let Some(this) = weak.upgrade() else { return };
            let root = this.project.borrow().root.clone();
            config::update(|c| c.set_goal(root, s.value() as u64));
            let wc = this.word_count.borrow().clone();
            if let Some(wc) = wc {
                let goal = this.word_goal();
                this.words_label.set_label(&if goal > 0 {
                    trf("{} / {} words", &[&thousands(wc.total), &thousands(goal)])
                } else {
                    words(wc.total)
                });
            }
        });
        self.words_popover.set_child(Some(&body));
    }

    /// Abre el panel de problemas con el de esa línea seleccionado.
    pub(super) fn show_issue(&self, rel: &Path, line: u32) {
        self.issues_view.set_visible_child_name("issues");
        self.issues_btn.set_active(true);
        let idx = self.issues.borrow().iter().position(|i| i.file.as_deref() == Some(rel) && i.line == Some(line));
        if let Some(row) = idx.and_then(|i| self.issues_list.row_at_index(i as i32)) {
            self.issues_list.select_row(Some(&row));
            row.grab_focus();
        }
    }

    pub(super) fn set_status(&self, status: Status, text: &str) {
        let busy = status == Status::Busy;
        // While it compiles the same button stops it.
        self.compile_btn.set_icon_name(if busy { "rx-stop-symbolic" } else { "rx-play-symbolic" });
        self.compile_btn.set_action_name(Some(if busy { "win.stop" } else { "win.compile" }));
        self.compile_btn.set_tooltip_text(Some(&crate::commands::tooltip(if busy { "win.stop" } else { "win.compile" })));
        if let Some(a) = self.window.lookup_action("stop").and_downcast::<gio::SimpleAction>() {
            a.set_enabled(busy);
        }
        self.pdf.set_compiling(busy);
        self.spinner.set_visible(busy);
        self.status_icon.set_visible(!busy);
        self.status_icon.set_icon_name(Some(match status {
            Status::Ok | Status::Busy => "rx-ok-symbolic",
            Status::Warning => "rx-warning-symbolic",
            Status::Error => "rx-error-symbolic",
        }));
        for class in ["ok", "warning", "error", "busy"] {
            self.issues_btn.remove_css_class(class);
        }
        self.issues_btn.add_css_class(match status {
            Status::Ok => "ok",
            Status::Warning => "warning",
            Status::Error => "error",
            Status::Busy => "busy",
        });
        self.status.set_label(text);
        self.update_phone();
    }

    pub(super) fn fill_issues(&self, issues: &[ShownIssue]) {
        crate::ui::clear(&self.issues_list);
        for issue in issues {
            let (icon, class) = match issue.severity {
                Severity::Error => ("rx-error-symbolic", "error"),
                Severity::Warning | Severity::Badbox => ("rx-warning-symbolic", "warning"),
            };
            let row = gtk::Box::builder().spacing(8).margin_start(6).margin_end(6).build();
            row.append(&gtk::Image::builder().icon_name(icon).css_classes([class]).build());
            let location = match (&issue.file, issue.line) {
                (Some(f), Some(l)) => format!("{}:{l}", f.display()),
                (Some(f), None) => f.display().to_string(),
                (None, Some(l)) => trf("line {}", &[&l]),
                (None, None) => String::new(),
            };
            if !location.is_empty() {
                row.append(&gtk::Label::builder().label(location).css_classes(["dim-label", "monospace"]).build());
            }
            row.append(
                &gtk::Label::builder()
                    .label(&issue.message)
                    .xalign(0.0)
                    .hexpand(true)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .tooltip_text(&issue.message)
                    .build(),
            );
            row.append(&self.issue_help_button(issue));
            self.issues_list.append(&row);
        }
        self.issues_view.set_visible_child_name("issues");
    }

    /// "?" next to a problem: what it means and how to fix it.
    pub(super) fn issue_help_button(&self, issue: &ShownIssue) -> gtk::MenuButton {
        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).width_request(380).css_classes(["issue-help"]).build();
        let label = |text: &str, classes: &[&str]| gtk::Label::builder().label(text).xalign(0.0).wrap(true).max_width_chars(56).selectable(true).css_classes(classes.to_vec()).build();
        content.append(&label(&issue.message, &["heading"]));
        match crate::explain::explain(&issue.message) {
            Some((what, fix)) => {
                content.append(&label(what, &[]));
                content.append(&label(&trf("How to fix: {}", &[&fix]), &["bubble-fix"]));
            }
            None => content.append(&label(tr("rutex has no built-in explanation for this message."), &["dim-label"])),
        }
        let scroller = gtk::ScrolledWindow::builder().child(&content).propagate_natural_height(true).max_content_height(460).hscrollbar_policy(gtk::PolicyType::Never).build();
        gtk::MenuButton::builder()
            .icon_name("rx-question-symbolic")
            .tooltip_text(tr("What does this mean?"))
            .popover(&gtk::Popover::builder().child(&scroller).build())
            .css_classes(["flat", "circular"])
            .valign(gtk::Align::Center)
            .build()
    }

    /// "File `x.sty' not found": banner with the package that provides it.
    pub(super) fn suggest_packages(self: &Rc<Self>, issues: &[ShownIssue]) {
        let files = crate::missing::missing_files(issues.iter().filter(|i| i.severity == Severity::Error).map(|i| i.message.as_str()));
        if files.is_empty() || !crate::missing::available() {
            self.missing_banner.set_revealed(false);
            return;
        }
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || files.into_iter().map(|f| {
                let p = crate::missing::lookup(&f);
                (f, p)
            }).collect::<Vec<_>>()).await.unwrap_or_default();
            let Some(this) = weak.upgrade() else { return };
            let packages: Vec<String> = found.iter().filter_map(|(_, p)| p.as_ref()?.arch_package()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
            let unknown: Vec<&str> = found.iter().filter(|(_, p)| p.is_none()).map(|(f, _)| f.as_str()).collect();
            let files: Vec<&str> = found.iter().filter(|(_, p)| p.is_some()).map(|(f, _)| f.as_str()).collect();
            // The system's own TeX is updated with its packages; any other
            // (MacTeX, TinyTeX…) with its own tool.
            let program = |name: &str| gtk::glib::find_program_in_path(name);
            let has_pacman = program("pacman").is_some() && program("latexmk").is_some_and(|p| p.starts_with("/usr/bin"));
            let tex_packages: Vec<String> = found.iter().filter_map(|(_, p)| p.as_ref().map(|p| p.package.clone())).collect();
            let command = if has_pacman {
                format!("sudo pacman -S --needed {}", packages.join(" "))
            } else if program("tlmgr").is_some() {
                format!("{}tlmgr install {}", if cfg!(target_os = "macos") { "sudo " } else { "" }, tex_packages.join(" "))
            } else {
                String::new()
            };
            let mut text = String::new();
            if !tex_packages.is_empty() {
                text = if has_pacman {
                    trf("Missing {}: install {}", &[&files.join(", "), &packages.join(" ")])
                } else {
                    trf("Missing {}: it is in the TeX Live package {}", &[&files.join(", "), &tex_packages.join(", ")])
                };
            }
            if !unknown.is_empty() {
                if !text.is_empty() {
                    text.push_str(" · ");
                }
                text.push_str(&trf("{} is not in TeX Live: check the name", &[&unknown.join(", ")]));
            }
            this.missing_banner.set_title(&glib::markup_escape_text(&text));
            this.missing_banner.set_button_label((!command.is_empty() && !tex_packages.is_empty()).then(|| tr("Copy install command")));
            *this.install_command.borrow_mut() = command;
            this.missing_banner.set_revealed(true);
        });
    }

    pub(super) fn stop_compiling(&self) {
        let mut st = self.compile.borrow_mut();
        st.pending = false;
        st.stopped = true;
        if let Some(pid) = st.pid {
            compiler::kill(pid);
        }
    }

    pub(super) fn clean(self: &Rc<Self>) {
        if let Some(pid) = self.compile.borrow_mut().pid.take() {
            compiler::kill(pid);
        }
        let dir = self.project.borrow().build_dir.clone();
        let _ = fs::remove_dir_all(&dir);
        self.pdf_mtime.set(None);
        self.toast(tr("Auxiliary files removed"));
        // Si había una compilación en marcha, su final relanzará otra.
        if self.compile.borrow().running {
            self.compile.borrow_mut().pending = true;
        } else {
            self.compile();
        }
    }

    /// "Check before submitting" window, from the last build and the index.
    pub(super) fn show_check(self: &Rc<Self>) {
        let groups = {
            let issues = self.issues.borrow();
            let badboxes = self.badboxes.borrow();
            let warnings: Vec<crate::check::Logged> = issues.iter().map(|i| (i.message.as_str(), i.file.clone(), i.line)).collect();
            let boxes: Vec<crate::check::Logged> = badboxes.iter().map(|i| (i.message.as_str(), i.file.clone(), i.line)).collect();
            crate::check::build(&self.data.borrow().index, &warnings, &boxes)
        };
        let total: usize = groups.iter().map(|g| g.items.len()).sum();

        let page = adw::PreferencesPage::new();
        let dialog = adw::Dialog::builder().title(tr("Check before submitting")).content_width(640).content_height(640).build();
        if total == 0 {
            let ok = adw::StatusPage::builder()
                .icon_name("rx-ok-symbolic")
                .title(tr("Ready to submit"))
                .description(tr("No undefined references, unused labels or citations, margin overflows or to-do notes."))
                .build();
            let group = adw::PreferencesGroup::new();
            group.add(&ok);
            page.add(&group);
        } else {
            let intro = adw::PreferencesGroup::builder().description(tr("Based on the last build. Click an item to go to it.")).build();
            page.add(&intro);
        }
        for g in groups.iter().filter(|g| !g.items.is_empty()) {
            let group = adw::PreferencesGroup::builder().title(format!("{} ({})", tr(g.title), g.items.len())).build();
            for item in g.items.iter().take(200) {
                let location = match (&item.file, item.line) {
                    (Some(f), Some(l)) => format!("{}:{l}", f.display()),
                    (Some(f), None) => f.display().to_string(),
                    _ => String::new(),
                };
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&item.text))
                    .subtitle(glib::markup_escape_text(&location))
                    .activatable(item.file.is_some())
                    .build();
                row.add_prefix(&gtk::Image::from_icon_name(g.icon));
                if let Some(file) = item.file.clone() {
                    let line = item.line.unwrap_or(1);
                    let (weak, dlg) = (Rc::downgrade(self), dialog.clone());
                    row.connect_activated(move |_| {
                        dlg.close();
                        if let Some(this) = weak.upgrade() {
                            this.goto(&file, line);
                        }
                    });
                }
                group.add(&row);
            }
            page.add(&group);
        }
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());
        toolbar.set_content(Some(&page));
        dialog.set_child(Some(&toolbar));
        dialog.present(Some(&self.window));
    }
}

fn words(n: u64) -> String {
    if n == 1 { tr("1 word").to_string() } else { trf("{} words", &[&thousands(n)]) }
}
