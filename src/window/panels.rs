//! Sidebar pages about the document's contents: references and notes, plus the
//! dialogs that insert a citation or a cross-reference.

use super::*;
use crate::index::BibEntry;
use crate::picker::{self, Choice};
use crate::ui::{self, Item};

fn entry_choice(e: &BibEntry) -> Choice {
    let detail = [e.author.clone(), e.year.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    Choice { icon: "rx-file-bib-symbolic", title: if e.title.is_empty() { e.key.clone() } else { e.title.clone() }, detail, tag: e.key.clone() }
}

/// The citation command the document uses most.
fn cite_command(text: &str) -> &'static str {
    ["cite", "parencite", "autocite", "textcite", "citep", "citet", "footcite"]
        .into_iter()
        .max_by_key(|c| (text.matches(&format!("\\{c}{{")).count() + text.matches(&format!("\\{c}[")).count(), *c == "cite"))
        .unwrap_or("cite")
}

/// If the cursor is inside `\cite{…}`, how to add a key there: how many
/// characters to move forward first (never cut a key in two), and what goes
/// before and after the new key.
fn inside_citation(before: &str, after: &str) -> Option<(i32, &'static str, &'static str)> {
    let open = before.rfind('{')?;
    if before[open..].contains('}') {
        return None;
    }
    // Back to the name, over [see][p.~3] and the star.
    let mut head = before[..open].trim_end();
    while let Some(inside) = head.strip_suffix(']') {
        head = inside[..inside.rfind('[')?].trim_end();
    }
    let head = head.trim_end_matches('*');
    let name = &head[head.rfind('\\')? + 1..];
    if !name.chars().all(|c| c.is_ascii_alphabetic()) || !name.to_lowercase().contains("cite") {
        return None;
    }
    let is_key = |c: char| !c.is_whitespace() && !matches!(c, ',' | '}' | '{' | '%' | '\\');
    let keys = &before[open + 1..];
    let skip = if keys.ends_with(is_key) { after.chars().take_while(|c| is_key(*c)).count() } else { 0 };
    let rest: String = after.chars().skip(skip).collect();
    let first = keys.trim_end().is_empty() || keys.trim_end().ends_with(',');
    Some((skip as i32, if first { "" } else { ", " }, if rest.trim_start().starts_with(is_key) { ", " } else { "" }))
}

impl ProjectWindow {
    /// Opens the library with the entries that match the filter.
    pub(super) fn fill_library(self: &Rc<Self>) {
        let query = self.library_filter.text().to_lowercase();
        let entries: Vec<BibEntry> = {
            let data = self.data.borrow();
            let mut all: Vec<BibEntry> = data
                .index
                .bib
                .iter()
                .filter(|e| {
                    let text = format!("{} {} {} {}", e.title, e.author, e.year, e.key).to_lowercase();
                    query.split_whitespace().all(|w| text.contains(w))
                })
                .cloned()
                .collect();
            all.sort_by_key(|e| (e.author.to_lowercase(), e.year.clone()));
            all
        };
        let same = {
            let shown = self.library_shown.borrow();
            shown.len() == entries.len() && shown.iter().zip(&entries).all(|(a, b)| (&a.key, &a.title, &a.author, &a.year, a.line) == (&b.key, &b.title, &b.author, &b.year, b.line))
        };
        let cited: std::collections::HashSet<String> = self.data.borrow().index.cites_used.iter().map(|c| c.text.clone()).collect();
        if !same || self.library_list.first_child().is_none() {
            ui::clear(&self.library_list);
            for e in &entries {
                let choice = Choice { tag: String::new(), ..entry_choice(e) };
                let row = picker::row(&choice);
                row.set_tooltip_text(Some(&format!("{}\n{}\n{}", e.title, e.author, e.key)));
                self.library_list.append(&row);
            }
            *self.library_shown.borrow_mut() = entries.clone();
        }
        // Dimmed until it is cited.
        for (i, e) in entries.iter().enumerate() {
            if let Some(row) = self.library_list.row_at_index(i as i32) {
                if cited.contains(&e.key) || self.data.borrow().index.nocite_all {
                    row.remove_css_class("unused");
                } else {
                    row.add_css_class("unused");
                }
            }
        }
    }

    pub(super) fn fill_notes(&self) {
        ui::clear(&self.notes_list);
        for t in &self.data.borrow().index.todos {
            let c = Choice { icon: "rx-notes-symbolic", title: t.text.clone(), detail: format!("{}:{}", t.file.display(), t.line), tag: String::new() };
            let row = picker::row(&c);
            row.set_tooltip_text(Some(&t.text));
            self.notes_list.append(&row);
        }
    }

    pub(super) fn connect_panels(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.library_filter.connect_search_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.fill_library();
            }
        });
        let weak = Rc::downgrade(self);
        self.library_list.connect_row_activated(move |_, row| {
            let Some(this) = weak.upgrade() else { return };
            let key = this.library_shown.borrow().get(row.index() as usize).map(|e| e.key.clone());
            if let Some(key) = key {
                this.cite(&key);
            }
        });
        // Right click: cite it, see it in the .bib file, copy its key.
        let click = gtk::GestureClick::builder().button(gtk::gdk::BUTTON_SECONDARY).build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |g, _, x, y| {
            let Some(this) = weak.upgrade() else { return };
            let Some(row) = this.library_list.row_at_y(y as i32) else { return };
            let Some(e) = this.library_shown.borrow().get(row.index() as usize).cloned() else { return };
            g.set_state(gtk::EventSequenceState::Claimed);
            ui::context_menu(&this.library_list, x, y, vec![
                Item::action("rx-cite-symbolic", tr("Cite at the cursor"), "win.cite-key", &e.key),
                Item::action("rx-file-bib-symbolic", tr("Open in the .bib file"), "win.show-key", &e.key),
                Item::action("rx-copy-symbolic", tr("Copy key"), "win.copy-key", &e.key),
            ]);
        });
        self.library_list.add_controller(click);

        let weak = Rc::downgrade(self);
        self.notes_list.connect_row_activated(move |_, row| {
            let Some(this) = weak.upgrade() else { return };
            let target = this.data.borrow().index.todos.get(row.index() as usize).map(|t| (t.file.clone(), t.line));
            if let Some((file, line)) = target {
                this.goto(&file, line);
            }
        });
    }

    pub(super) fn show_key(self: &Rc<Self>, key: &str) {
        let at = self.data.borrow().index.bib.iter().find(|e| e.key == key).map(|e| (e.file.clone(), e.line));
        if let Some((file, line)) = at {
            self.goto(&file, line);
        }
    }

    /// Inserts a citation: a new command, or one more key in the one at the cursor.
    pub(super) fn cite(self: &Rc<Self>, key: &str) {
        let tex_open = self.editor.current().is_some_and(|c| crate::project::has_ext(&c, "tex"));
        let Some(view) = self.editor.current_view().filter(|_| tex_open) else {
            self.toast(tr("Open a .tex file first"));
            return;
        };
        let buffer = view.buffer();
        let (s, e) = buffer.bounds();
        let it = buffer.iter_at_mark(&buffer.get_insert());
        let (mut start, mut end) = (it, it);
        start.set_line_offset(0);
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        let text = match inside_citation(&buffer.text(&start, &it, true), &buffer.text(&it, &end, true)) {
            Some((skip, before, after)) => {
                buffer.place_cursor(&buffer.iter_at_offset(it.offset() + skip));
                format!("{before}{key}{after}")
            }
            None => format!("\\{}{{{key}}}", cite_command(&buffer.text(&s, &e, true))),
        };
        self.editor.insert_at_cursor(&text);
    }

    pub(super) fn cite_picker(self: &Rc<Self>) {
        let mut entries = self.data.borrow().index.bib.clone();
        entries.sort_by_key(|e| e.author.to_lowercase());
        let choices = entries.iter().map(entry_choice).collect();
        let weak = Rc::downgrade(self);
        picker::show(&self.window, tr("Insert citation"), tr("Author, title, year or key…"), tr("No references match. Add one from its DOI with “Reference from DOI or arXiv”."), choices, move |i| {
            if let Some(this) = weak.upgrade() {
                this.cite(&entries[i].key);
            }
        });
    }

    pub(super) fn ref_picker(self: &Rc<Self>) {
        let p = self.project.borrow().clone();
        let main_src = fs::read_to_string(p.root.join(&p.main)).unwrap_or_default();
        let cleveref = crate::insert::uses_package(&p.root, &main_src, "cleveref");
        let labels = self.data.borrow().index.labels.clone();
        let mut names = Vec::new();
        let choices = labels
            .iter()
            .map(|l| {
                let (kind, title) = crate::editor::describe_label(&p.root, &self.data.borrow().index, &l.file, l.line);
                let equation = kind == tr("Equation");
                names.push(if cleveref { format!("\\cref{{{}}}", l.name) } else if equation { format!("\\eqref{{{}}}", l.name) } else { format!("\\ref{{{}}}", l.name) });
                let icon = match kind {
                    k if k == tr("Figure") => "rx-image-symbolic",
                    k if k == tr("Table") => "rx-table-symbolic",
                    k if k == tr("Equation") => "rx-math-symbolic",
                    k if k == tr("Code") => "rx-code-symbolic",
                    k if k == tr("Reference") => "rx-ref-symbolic",
                    _ => "rx-heading-symbolic",
                };
                Choice { icon, title: title.unwrap_or_else(|| l.name.clone()), detail: format!("{kind} · {}:{}", l.file.display(), l.line), tag: l.name.clone() }
            })
            .collect();
        let weak = Rc::downgrade(self);
        picker::show(&self.window, tr("Insert cross-reference"), tr("Figure, table, section, equation…"), tr("No labels match. Give things a name with \\label{…} to refer to them."), choices, move |i| {
            if let Some(this) = weak.upgrade()
                && !this.editor.insert_at_cursor(&names[i])
            {
                this.toast(tr("Open a .tex file first"));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_used_command() {
        assert_eq!(cite_command("\\cite{a} \\parencite{b} \\parencite[1]{c}"), "parencite");
        assert_eq!(cite_command(""), "cite");
    }

    #[test]
    fn adds_to_an_open_citation() {
        // What the text becomes, with the cursor at "|".
        let cite = |s: &str| {
            let (before, after) = s.split_once('|').unwrap();
            let (skip, a, b) = inside_citation(before, after)?;
            let (kept, rest) = after.split_at(skip as usize);
            Some(format!("{before}{kept}{a}NEW{b}{rest}"))
        };
        let is = |s: &str, new: &str| assert_eq!(cite(s).as_deref(), Some(new));
        is("as in \\cite{knuth|", "as in \\cite{knuth, NEW");
        is("as in \\cite{knuth|}", "as in \\cite{knuth, NEW}");
        is("as in \\cite{knu|th}", "as in \\cite{knuth, NEW}");
        is("as in \\cite{|knuth}", "as in \\cite{NEW, knuth}");
        is("as in \\cite{a, |b}", "as in \\cite{a, NEW, b}");
        is("as in \\cite{a|, b}", "as in \\cite{a, NEW, b}");
        is("as in \\parencite[p.~3]{|}", "as in \\parencite[p.~3]{NEW}");
        is("as in \\parencite[see page 3][here]{|}", "as in \\parencite[see page 3][here]{NEW}");
        is("as in \\textcite*{knuth, |}", "as in \\textcite*{knuth, NEW}");
        assert_eq!(cite("as in \\cite{knuth}|"), None);
        assert_eq!(cite("see \\textbf{bold|"), None);
        assert_eq!(cite("a {group|}"), None);
    }
}
