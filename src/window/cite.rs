//! Inserting references, images and tables.

use super::*;

impl ProjectWindow {
    pub(super) fn add_reference_dialog(self: &Rc<Self>) {
        let entry = gtk::Entry::builder().placeholder_text("10.1145/361604.361612 · arXiv:1706.03762").activates_default(true).build();
        let dialog = adw::AlertDialog::builder()
            .heading(tr("Add a reference"))
            .body(tr("Paste a DOI, an arXiv id or a link to either. The entry is added to your .bib and cited at the cursor."))
            .extra_child(&entry)
            .default_response("add")
            .close_response("cancel")
            .build();
        dialog.add_responses(&[("cancel", tr("Cancel")), ("add", tr("Add"))]);
        dialog.set_response_appearance("add", adw::ResponseAppearance::Suggested);
        let weak = Rc::downgrade(self);
        let input = entry.clone();
        dialog.connect_response(Some("add"), move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let Some(ident) = crate::refs::parse_identifier(&input.text()) else {
                this.toast(tr("That does not look like a DOI or an arXiv id"));
                return;
            };
            this.toast(tr("Looking up the reference…"));
            let weak = Rc::downgrade(&this);
            glib::spawn_future_local(async move {
                let bib = gio::spawn_blocking(move || crate::refs::fetch(&ident)).await.unwrap_or_else(|_| Err("thread".into()));
                let Some(this) = weak.upgrade() else { return };
                match bib {
                    Ok(bib) => this.add_bibtex(&bib),
                    Err(e) => this.toast(&trf("Could not get the reference: {}", &[&e])),
                }
            });
        });
        dialog.present(Some(&self.window));
        entry.grab_focus();
    }

    pub(super) fn zotero_cite(self: &Rc<Self>) {
        self.toast(tr("Pick the references in Zotero…"));
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let bib = gio::spawn_blocking(crate::refs::zotero_cayw).await.unwrap_or_else(|_| Err("thread".into()));
            let Some(this) = weak.upgrade() else { return };
            match bib {
                Ok(bib) if bib.trim().is_empty() => {}
                Ok(bib) => this.add_bibtex(&bib),
                Err(_) => this.toast(tr("Could not reach Zotero: open it and install the Better BibTeX add-on")),
            }
        });
    }

    /// Adds BibTeX entries to the project's .bib and cites them at the cursor.
    pub(super) fn add_bibtex(self: &Rc<Self>, bibtex: &str) {
        let p = self.project.borrow().clone();
        let main_src = fs::read_to_string(p.root.join(&p.main)).unwrap_or_default();
        let (bib, created) = crate::refs::target_bib(&p.root, &main_src, &p.files);
        match crate::refs::add_to_bib(&p.root, &bib, bibtex) {
            Ok(keys) if !keys.is_empty() => {
                let cite = format!("\\cite{{{}}}", keys.join(", "));
                let inserted = self.editor.insert_at_cursor(&cite);
                self.refresh_files();
                self.refresh_index();
                let mut msg = trf("Added to {}: {}", &[&bib.display(), &keys.join(", ")]);
                if created {
                    msg.push_str(&trf(" — add \\addbibresource{{}} to your preamble", &[&bib.display()]));
                } else if !inserted {
                    msg.push_str(&trf(" — cite it with {}", &[&cite]));
                }
                self.toast(&msg);
            }
            Ok(_) => self.toast(tr("No entries found")),
            Err(e) => self.toast(&trf("Could not write the .bib file: {}", &[&e])),
        }
    }

    /// File chooser for "Insert image…" / "Insert table from CSV…".
    pub(super) fn pick_and_insert(self: &Rc<Self>, image: bool) {
        if self.editor.current_view().is_none() {
            self.toast(tr("Open a .tex file first"));
            return;
        }
        let filter = gtk::FileFilter::new();
        if image {
            filter.set_name(Some(tr("Images")));
            for ext in crate::insert::IMAGE_EXTS {
                filter.add_suffix(ext);
            }
        } else {
            filter.set_name(Some("CSV"));
            for ext in ["csv", "tsv", "txt"] {
                filter.add_suffix(ext);
            }
        }
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder().title(if image { tr("Insert image") } else { tr("Insert table from CSV") }).filters(&filters).modal(true).build();
        let weak = Rc::downgrade(self);
        dialog.open(Some(&self.window), gio::Cancellable::NONE, move |res| {
            let (Some(this), Some(path)) = (weak.upgrade(), res.ok().and_then(|f| f.path())) else { return };
            if image {
                if let Some(view) = this.editor.current_view() {
                    this.editor.insert_files(&view, &[path], None);
                }
            } else {
                let ok = fs::read_to_string(&path).map(|csv| this.editor.insert_csv(&csv)).unwrap_or(false);
                if !ok {
                    this.toast(tr("That file does not look like a table (same number of columns in every row)"));
                }
            }
        });
    }
}

impl ProjectWindow {
    /// Table editor: the table at the cursor, or a new one.
    pub(super) fn table_dialog(self: &Rc<Self>) {
        use crate::tableedit::{self, Found, Table};
        let Some(view) = self.editor.current_view() else {
            self.toast(tr("Open a .tex file first"));
            return;
        };
        let buffer = view.buffer();
        let (s, e) = buffer.bounds();
        let text = buffer.text(&s, &e, true).to_string();
        let cursor = buffer.iter_at_mark(&buffer.get_insert());
        let byte = text.char_indices().nth(cursor.offset() as usize).map_or(text.len(), |(b, _)| b);
        let weak = Rc::downgrade(self);
        match tableedit::table_at(&text, byte) {
            Found::TooComplex => self.toast(tr("That table has merged cells or special columns: edit it in the text")),
            Found::Table(table, range) => {
                let chars = |b: usize| text[..b].chars().count() as i32;
                let (from, to) = (chars(range.start), chars(range.end));
                let line = text[..range.start].rsplit('\n').next().unwrap_or("");
                let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
                let old = text[range].to_string();
                tableedit::show(&self.window, table, true, move |t| {
                    let (mut a, mut b) = (buffer.iter_at_offset(from), buffer.iter_at_offset(to));
                    // The document may have changed meanwhile (a sync, say).
                    if buffer.text(&a, &b, true) != old {
                        if let Some(this) = weak.upgrade() {
                            this.toast(tr("The document changed while the table was open; nothing was replaced"));
                        }
                        return;
                    }
                    buffer.begin_user_action();
                    buffer.delete(&mut a, &mut b);
                    buffer.insert(&mut a, &t.to_latex(&indent));
                    buffer.end_user_action();
                    view.grab_focus();
                });
            }
            Found::None => {
                let p = self.project.borrow().clone();
                let main_src = fs::read_to_string(p.root.join(&p.main)).unwrap_or_default();
                let booktabs = crate::insert::uses_package(&p.root, &main_src, "booktabs");
                tableedit::show(&self.window, Table::empty(3, 3, booktabs), false, move |t| {
                    let caption = tr("Table caption");
                    let text = format!("\\begin{{table}}[htbp]\n  \\centering\n  \\caption{{{caption}}}\n  \\label{{tab:}}\n  {}\n\\end{{table}}", t.to_latex("  "));
                    if let Some(this) = weak.upgrade() {
                        this.editor.insert_block(&text, caption);
                    }
                });
            }
        }
    }
}
