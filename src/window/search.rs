//! Search and replace across the project (sidebar page).

use super::*;

impl ProjectWindow {
    pub(super) fn find_in_project(self: &Rc<Self>) {
        self.show_sidebar("search");
        if let Some(view) = self.editor.current_view() {
            let buffer = view.buffer();
            if let Some((s, e)) = buffer.selection_bounds()
                && s.line() == e.line()
            {
                self.search.entry.set_text(&buffer.text(&s, &e, true));
            }
        }
        self.search.entry.grab_focus();
    }

    pub(super) fn connect_search(self: &Rc<Self>) {
        let rerun = |this: &Rc<Self>| {
            let weak = Rc::downgrade(this);
            move || {
                if let Some(this) = weak.upgrade() {
                    this.run_search();
                }
            }
        };
        let f = rerun(self);
        self.search.entry.connect_search_changed(move |_| f());
        let f = rerun(self);
        self.search.case.connect_toggled(move |_| f());
        let f = rerun(self);
        self.search.word.connect_toggled(move |_| f());

        let weak = Rc::downgrade(self);
        self.search.results.connect_row_activated(move |_, row| {
            let Some(this) = weak.upgrade() else { return };
            let hit = this.search_hits.borrow().get(row.index() as usize).cloned().flatten();
            if let Some(hit) = hit {
                this.goto(&hit.file, hit.line);
                if let Some(view) = this.editor.current_view() {
                    let buffer = view.buffer();
                    if let Some(start) = buffer.iter_at_line(hit.line as i32 - 1) {
                        // Select the match (the shown text may start later in the line).
                        let line_text = {
                            let mut end = start;
                            end.forward_to_line_end();
                            buffer.text(&start, &end, true).to_string()
                        };
                        let shown: String = hit.text.chars().take(hit.col + hit.len).collect();
                        let offset = line_text.find(&shown).map(|b| line_text[..b].chars().count()).unwrap_or(0) + hit.col;
                        let a = buffer.iter_at_offset(start.offset() + offset as i32);
                        let b = buffer.iter_at_offset(start.offset() + (offset + hit.len) as i32);
                        buffer.select_range(&a, &b);
                    }
                }
            }
        });

        let weak = Rc::downgrade(self);
        self.search.replace_btn.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.replace_in_project();
            }
        });
    }

    pub(super) fn search_options(&self) -> crate::search::Options {
        crate::search::Options { case_sensitive: self.search.case.is_active(), whole_word: self.search.word.is_active() }
    }

    pub(super) fn run_search(self: &Rc<Self>) {
        let query = self.search.entry.text().to_string();
        let generation = self.search_generation.get() + 1;
        self.search_generation.set(generation);
        self.search.replace_btn.set_sensitive(!query.is_empty());
        if query.is_empty() {
            self.fill_search(&[]);
            self.search.summary.set_label("");
            return;
        }
        self.save();
        let p = self.project.borrow().clone();
        let opts = self.search_options();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let hits = gio::spawn_blocking(move || crate::search::search(&p.root, &p.files, &query, opts)).await.unwrap_or_default();
            let Some(this) = weak.upgrade() else { return };
            if this.search_generation.get() == generation {
                this.fill_search(&hits);
            }
        });
    }

    pub(super) fn fill_search(&self, hits: &[crate::search::Hit]) {
        while let Some(c) = self.search.results.first_child() {
            self.search.results.remove(&c);
        }
        let accent = crate::theme::palette().map(|p| p.accent).unwrap_or_else(|| "#3584e4".into());
        let mut rows: Vec<Option<crate::search::Hit>> = Vec::new();
        let mut last_file: Option<&Path> = None;
        let files = hits.iter().map(|h| &h.file).collect::<std::collections::HashSet<_>>().len();
        for hit in hits {
            if last_file != Some(hit.file.as_path()) {
                last_file = Some(hit.file.as_path());
                let header = gtk::Box::builder().spacing(6).margin_top(6).build();
                header.append(&gtk::Image::from_icon_name(crate::editor::file_icon(&hit.file)));
                header.append(&gtk::Label::builder().label(hit.file.display().to_string()).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Start).css_classes(["heading"]).build());
                let row = gtk::ListBoxRow::builder().child(&header).activatable(false).selectable(false).build();
                self.search.results.append(&row);
                rows.push(None);
            }
            let chars: Vec<char> = hit.text.chars().collect();
            let esc = |s: &[char]| glib::markup_escape_text(&s.iter().collect::<String>()).to_string();
            let end = (hit.col + hit.len).min(chars.len());
            let lead = chars[..hit.col].iter().take_while(|c| c.is_whitespace()).count();
            let markup = format!(
                "<span alpha=\"60%\">{}</span>  {}<span weight=\"bold\" foreground=\"{accent}\">{}</span>{}",
                hit.line,
                esc(&chars[lead..hit.col]),
                esc(&chars[hit.col..end]),
                esc(&chars[end..]),
            );
            let label = gtk::Label::builder().label(markup).use_markup(true).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
            self.search.results.append(&label);
            rows.push(Some(hit.clone()));
        }
        *self.search_hits.borrow_mut() = rows;
        self.search.summary.set_label(&if hits.is_empty() {
            if self.search.entry.text().is_empty() { String::new() } else { tr("No results").to_string() }
        } else {
            trf("{} results in {} files", &[&hits.len(), &files])
        });
    }

    pub(super) fn replace_in_project(self: &Rc<Self>) {
        let query = self.search.entry.text().to_string();
        if query.is_empty() {
            return;
        }
        let replacement = self.search.replace.text().to_string();
        self.save();
        let p = self.project.borrow().clone();
        let opts = self.search_options();
        let history = self.history.clone();
        let label = trf("Before replacing “{}”", &[&query]);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                if let Some(h) = &history {
                    h.snapshot(Some(&label))?;
                }
                crate::search::replace_all(&p.root, &p.files, &query, &replacement, opts)
            })
            .await;
            let Some(this) = weak.upgrade() else { return };
            match result {
                Ok(Ok((n, files))) => {
                    this.editor.reload_external();
                    this.toast(&trf("Replaced {} occurrences in {} files", &[&n, &files]));
                    this.run_search();
                    this.compile();
                }
                Ok(Err(e)) => this.toast(&trf("Could not replace: {}", &[&e])),
                Err(_) => {}
            }
        });
    }
}
