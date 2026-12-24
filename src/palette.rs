//! One box to reach everything: commands, files and sections. `Ctrl+K` opens it
//! on everything, `Ctrl+P` on files and `Ctrl+R` on sections; typing `>`, `@` or
//! `:` first switches between them, so any of the three gets anywhere.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::commands;
use crate::i18n::{tr, trf};
use crate::index::Section;

const MAX_RESULTS: usize = 60;

#[derive(Clone)]
pub enum Target {
    File(PathBuf),
    Section(PathBuf, u32),
    Line(u32),
    Command(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Everything,
    Files,
    Sections,
}

struct Row {
    score: i32,
    icon: &'static str,
    title: String,
    detail: String,
    group: &'static str,
    target: Target,
}

impl Row {
    fn command(&self) -> Option<&'static str> {
        match &self.target {
            Target::Command(a) => Some(a),
            _ => None,
        }
    }
}

pub struct Source {
    pub files: Vec<PathBuf>,
    pub sections: Vec<Section>,
    /// Whether an action can run now (`win.stop` only while compiling…).
    pub enabled: Box<dyn Fn(&str) -> bool>,
}

/// Puntuación difusa: todas las letras de `query` en orden dentro de `text`.
/// Premia las coincidencias seguidas, al inicio de palabra y en el nombre del archivo.
pub fn score(query: &str, text: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let text_l: Vec<char> = text.to_lowercase().chars().map(plain).collect();
    let name_start = text.rfind('/').map(|i| text[..=i].chars().count()).unwrap_or(0);
    let mut score = 0;
    let mut ti = 0;
    let mut prev: Option<usize> = None;
    for qc in query.to_lowercase().chars().filter(|c| !c.is_whitespace()).map(plain) {
        let found = (ti..text_l.len()).find(|&i| text_l[i] == qc)?;
        score += 1;
        if prev.is_some_and(|p| p + 1 == found) {
            score += 5;
        }
        if found == 0 || matches!(text_l[found - 1], '/' | '_' | '-' | '.' | ' ') {
            score += 3;
        }
        if found >= name_start {
            score += 2;
        }
        prev = Some(found);
        ti = found + 1;
    }
    // A igualdad, las rutas cortas primero.
    Some(score * 100 - text_l.len() as i32)
}

/// "Seccion" finds "Sección".
fn plain(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        c => c,
    }
}

/// A command matches by its name, or by a whole word of its synonyms. Letters
/// scattered over a long name are not a match: they only add noise.
fn command_score(query: &str, label: &str, words: &str) -> Option<i32> {
    let q: String = query.to_lowercase().chars().map(plain).collect();
    let l: String = label.to_lowercase().chars().map(plain).collect();
    if q.is_empty() {
        return Some(0);
    }
    let short = -(l.chars().count() as i32);
    if l.starts_with(&q) {
        return Some(4000 + short);
    }
    if l.split_whitespace().any(|w| w.starts_with(&q)) || l.contains(&format!(" {q}")) {
        return Some(3000 + short);
    }
    let w: String = words.to_lowercase().chars().map(plain).collect();
    // Every typed word starts some word of the name or the synonyms.
    if q.split_whitespace().all(|part| l.split_whitespace().chain(w.split_whitespace()).any(|x| x.starts_with(part))) {
        return Some(2000 + short);
    }
    None
}

fn command_rows(query: &str, source: &Source) -> Vec<Row> {
    commands::ALL
        .iter()
        .filter(|c| c.action != "win.palette" && (source.enabled)(c.action))
        .filter_map(|c| {
            let label = tr(c.label);
            Some(Row {
                score: command_score(query, label, &format!("{} {}", c.words, c.label))?,
                icon: c.icon,
                title: label.trim_end_matches('…').to_string(),
                detail: String::new(),
                group: tr(c.group.title()),
                target: Target::Command(c.action),
            })
        })
        .collect()
}

fn file_rows(query: &str, source: &Source) -> Vec<Row> {
    source
        .files
        .iter()
        .filter_map(|f| {
            Some(Row {
                score: score(query, &f.display().to_string())?,
                icon: crate::editor::file_icon(f),
                title: f.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                detail: f.parent().map(|p| p.display().to_string()).unwrap_or_default(),
                group: tr("Files"),
                target: Target::File(f.clone()),
            })
        })
        .collect()
}

fn section_rows(query: &str, source: &Source) -> Vec<Row> {
    source
        .sections
        .iter()
        .filter_map(|s| {
            Some(Row {
                score: score(query, &s.title)?,
                icon: "rx-heading-symbolic",
                title: s.title.clone(),
                detail: format!("{}:{}", s.file.display(), s.line),
                group: tr("Sections"),
                target: Target::Section(s.file.clone(), s.line),
            })
        })
        .collect()
}

/// Rows for what is typed, best first and grouped by kind.
fn results(text: &str, mode: Mode, source: &Source) -> Vec<Row> {
    let text = text.trim_start();
    let sorted = |mut rows: Vec<Row>, query: &str| {
        // With nothing typed, the natural order (of the document, of the table).
        if !query.is_empty() {
            rows.sort_by_key(|r| -r.score);
        }
        rows
    };
    if let Some(q) = text.strip_prefix('>') {
        return sorted(command_rows(q.trim(), source), q.trim());
    }
    if let Some(q) = text.strip_prefix('@') {
        return sorted(section_rows(q.trim(), source), q.trim());
    }
    if let Some(q) = text.strip_prefix(':') {
        return match q.trim().parse::<u32>() {
            Ok(n) if n > 0 => vec![Row { score: 0, icon: "rx-goto-symbolic", title: trf("Go to line {}", &[&n]), detail: String::new(), group: "", target: Target::Line(n) }],
            _ => Vec::new(),
        };
    }
    let q = text.trim();
    match mode {
        Mode::Files => sorted(file_rows(q, source), q),
        Mode::Sections => sorted(section_rows(q, source), q),
        Mode::Everything if q.is_empty() => command_rows("", source),
        Mode::Everything => {
            let mut out = sorted(command_rows(q, source), q);
            out.truncate(12);
            let mut files = sorted(file_rows(q, source), q);
            files.truncate(8);
            let mut sections = sorted(section_rows(q, source), q);
            // Fuzzy matches in long titles are mostly noise next to commands.
            sections.retain(|r| r.score > 450 * q.chars().count() as i32);
            sections.truncate(8);
            // The files go first when one is clearly what was typed.
            let file_first = files.first().is_some_and(|f| f.title.to_lowercase().starts_with(&q.to_lowercase())) && out.first().is_none_or(|c| c.score < 3000);
            for r in &mut out {
                r.group = tr("Actions");
            }
            if file_first {
                files.extend(out);
                files.extend(sections);
                files
            } else {
                out.extend(files);
                out.extend(sections);
                out
            }
        }
    }
}

pub fn show(parent: &impl IsA<gtk::Widget>, mode: Mode, source: Source, on_pick: impl Fn(Target) + 'static) {
    let hint = match mode {
        Mode::Everything => tr("Type an action, a file or a section…"),
        Mode::Files => tr("Go to file…"),
        Mode::Sections => tr("Go to section…"),
    };
    let entry = gtk::Entry::builder().placeholder_text(hint).primary_icon_name("rx-search-symbolic").hexpand(true).css_classes(["palette-entry"]).build();
    let list = gtk::ListBox::builder().css_classes(["palette-list"]).selection_mode(gtk::SelectionMode::Browse).build();
    let empty = gtk::Label::builder().label(tr("Nothing found")).css_classes(["dim-label"]).margin_top(28).margin_bottom(28).build();
    list.set_placeholder(Some(&empty));
    let scroller = gtk::ScrolledWindow::builder().child(&list).min_content_height(420).max_content_height(420).hscrollbar_policy(gtk::PolicyType::Never).build();
    let foot = gtk::Box::builder().spacing(14).css_classes(["palette-foot"]).build();
    for (key, what) in [(">", tr("actions")), ("@", tr("sections")), (":", tr("line"))] {
        let b = gtk::Box::builder().spacing(5).build();
        b.append(&gtk::Label::builder().label(key).css_classes(["key"]).build());
        b.append(&gtk::Label::new(Some(what)));
        foot.append(&b);
    }
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["palette"]).build();
    content.append(&entry);
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&scroller);
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&foot);
    let dialog = adw::Dialog::builder().title(tr("Command palette")).content_width(620).child(&content).css_classes(["palette-dialog"]).build();

    let rows: Rc<RefCell<Vec<(Target, &'static str)>>> = Rc::default();
    // A heading where the group changes.
    let r = rows.clone();
    list.set_header_func(move |row, before| {
        let r = r.borrow();
        let group = |row: &gtk::ListBoxRow| r.get(row.index() as usize).map_or("", |x| x.1);
        let (this, prev) = (group(row), before.map(group));
        if this.is_empty() || prev == Some(this) {
            row.set_header(None::<&gtk::Widget>);
        } else {
            row.set_header(Some(&gtk::Label::builder().label(this).xalign(0.0).css_classes(["menu-header"]).build()));
        }
    });

    let source = Rc::new(source);
    let fill = {
        let (list, rows, scroller) = (list.clone(), rows.clone(), scroller.clone());
        move |text: &str| {
            let found: Vec<Row> = results(text, mode, &source).into_iter().take(if text.is_empty() { usize::MAX } else { MAX_RESULTS }).collect();
            crate::ui::clear(&list);
            *rows.borrow_mut() = found.iter().map(|r| (r.target.clone(), r.group)).collect();
            for r in found {
                let line = gtk::Box::builder().spacing(11).build();
                line.append(&gtk::Image::builder().icon_name(r.icon).css_classes(["menu-icon"]).build());
                line.append(&gtk::Label::builder().label(&r.title).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build());
                line.append(&gtk::Label::builder().label(&r.detail).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Start).css_classes(["menu-detail"]).build());
                if let Some(k) = r.command().and_then(commands::key_label) {
                    line.append(&gtk::Label::builder().label(k).css_classes(["menu-key"]).build());
                }
                list.append(&line);
            }
            list.invalidate_headers();
            if let Some(first) = list.row_at_index(0) {
                list.select_row(Some(&first));
            }
            scroller.vadjustment().set_value(0.0);
        }
    };
    fill("");
    entry.connect_changed(move |e| fill(&e.text()));

    let on_pick = Rc::new(on_pick);
    let pick = {
        let (dialog, rows) = (dialog.downgrade(), rows.clone());
        move |index: i32| {
            let Some(target) = rows.borrow().get(index.max(0) as usize).map(|r| r.0.clone()) else { return };
            if let Some(d) = dialog.upgrade() {
                d.close();
            }
            // Once the dialog has given the focus back.
            let on_pick = on_pick.clone();
            glib::idle_add_local_once(move || on_pick(target));
        }
    };
    let p = pick.clone();
    list.connect_row_activated(move |_, row| p(row.index()));
    let l = list.clone();
    entry.connect_activate(move |_| pick(l.selected_row().map_or(0, |r| r.index())));

    // The arrows move over the list while the text keeps the focus.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (l, s) = (list.clone(), scroller.clone());
    keys.connect_key_pressed(move |_, key, _, _| {
        let delta: i32 = match key {
            gdk::Key::Down => 1,
            gdk::Key::Up => -1,
            gdk::Key::Page_Down => 9,
            gdk::Key::Page_Up => -9,
            _ => return glib::Propagation::Proceed,
        };
        let mut n = 0;
        while l.row_at_index(n).is_some() {
            n += 1;
        }
        if n == 0 {
            return glib::Propagation::Stop;
        }
        let current = l.selected_row().map_or(0, |r| r.index());
        // One step past the end wraps around.
        let next = if delta.abs() == 1 { (current + delta).rem_euclid(n) } else { (current + delta).clamp(0, n - 1) };
        if let Some(row) = l.row_at_index(next) {
            l.select_row(Some(&row));
            if let Some(b) = row.compute_bounds(&l) {
                let adj = s.vadjustment();
                let (top, bottom) = (b.y() as f64, (b.y() + b.height()) as f64);
                if next == 0 {
                    adj.set_value(0.0);
                } else if top < adj.value() {
                    adj.set_value(top - 30.0);
                } else if bottom > adj.value() + adj.page_size() {
                    adj.set_value(bottom - adj.page_size() + 6.0);
                }
            }
        }
        glib::Propagation::Stop
    });
    entry.add_controller(keys);

    dialog.set_focus(Some(&entry));
    dialog.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_scores() {
        assert!(score("intro", "capitulos/intro.tex").is_some());
        assert!(score("cpin", "capitulos/intro.tex").is_some());
        assert!(score("xyz", "capitulos/intro.tex").is_none());
        // Mejor en el nombre que en la carpeta.
        assert!(score("intro", "capitulos/intro.tex") > score("intro", "introduccion/otro.tex"));
        assert!(score("main", "main.tex") > score("main", "anexos/domain/notes.tex"));
    }

    fn source() -> Source {
        Source {
            files: vec!["main.tex".into(), "chapters/history.tex".into()],
            sections: vec![Section { level: 1, title: "Introducción".into(), file: "main.tex".into(), line: 9 }],
            enabled: Box::new(|_| true),
        }
    }

    #[test]
    fn finds_commands_by_name_and_synonym() {
        let first = |text: &str| match results(text, Mode::Everything, &source()).first().map(|r| r.target.clone()) {
            Some(Target::Command(a)) => a.to_string(),
            Some(Target::File(f)) => f.display().to_string(),
            Some(Target::Section(..)) => "section".into(),
            Some(Target::Line(n)) => n.to_string(),
            None => String::new(),
        };
        assert_eq!(first("version h"), "win.history");
        assert_eq!(first("negrita"), "win.bold");
        assert_eq!(first("synctex"), "win.forward-sync");
        assert_eq!(first("main"), "main.tex");
        assert_eq!(first(":42"), "42");
        assert_eq!(first("@introduccion"), "section");
        assert_eq!(first("zzzz"), "");
    }
}
