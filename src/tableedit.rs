//! Visual table editor: a grid of cells that writes a `tabular`. With the
//! cursor inside a table it edits that one, keeping its caption, its label and
//! everything around the rows.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::i18n::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Align {
    const ALL: [Align; 3] = [Align::Left, Align::Center, Align::Right];

    fn letter(self) -> char {
        match self {
            Align::Left => 'l',
            Align::Center => 'c',
            Align::Right => 'r',
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Align::Left => "rx-align-left-symbolic",
            Align::Center => "rx-align-center-symbolic",
            Align::Right => "rx-align-right-symbolic",
        }
    }

    fn xalign(self) -> f32 {
        match self {
            Align::Left => 0.0,
            Align::Center => 0.5,
            Align::Right => 1.0,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Table {
    /// LaTeX source of each cell, by rows.
    pub cells: Vec<Vec<String>>,
    pub align: Vec<Align>,
    pub header: bool,
    pub booktabs: bool,
}

impl Table {
    pub fn empty(rows: usize, cols: usize, booktabs: bool) -> Table {
        Table { cells: vec![vec![String::new(); cols]; rows], align: vec![Align::Left; cols], header: true, booktabs }
    }

    fn add_row(&mut self, at: usize) {
        self.cells.insert(at, vec![String::new(); self.align.len()]);
    }

    fn add_col(&mut self, at: usize) {
        self.align.insert(at, Align::Left);
        self.cells.iter_mut().for_each(|r| r.insert(at, String::new()));
    }

    fn remove_row(&mut self, at: usize) {
        if self.cells.len() > 1 {
            self.cells.remove(at);
        }
    }

    fn remove_col(&mut self, at: usize) {
        if self.align.len() > 1 {
            self.align.remove(at);
            self.cells.iter_mut().for_each(|r| _ = r.remove(at));
        }
    }

    /// The `tabular` environment, columns lined up in the source.
    pub fn to_latex(&self, indent: &str) -> String {
        let (top, mid, bottom) = if self.booktabs { ("\\toprule", "\\midrule", "\\bottomrule") } else { ("\\hline", "\\hline", "\\hline") };
        let spec: String = self.align.iter().map(|a| a.letter()).collect();
        let widths: Vec<usize> = (0..self.align.len()).map(|c| self.cells.iter().map(|r| r[c].trim().chars().count()).max().unwrap_or(0)).collect();
        let mut out = format!("\\begin{{tabular}}{{{spec}}}\n{indent}  {top}\n");
        for (i, row) in self.cells.iter().enumerate() {
            let cells: Vec<String> = row.iter().zip(&widths).map(|(c, w)| format!("{:<w$}", c.trim())).collect();
            out.push_str(&format!("{indent}  {} \\\\\n", cells.join(" & ").trim_end()));
            if i == 0 && self.header && self.cells.len() > 1 {
                out.push_str(&format!("{indent}  {mid}\n"));
            }
        }
        out.push_str(&format!("{indent}  {bottom}\n{indent}\\end{{tabular}}"));
        out
    }
}

/// Splits at `sep` outside braces and not escaped.
fn split_top<'a>(s: &'a str, sep: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let (mut depth, mut start, mut i) = (0, 0, 0);
    let bytes = s.as_bytes();
    while i < bytes.len() {
        if depth == 0 && s[i..].starts_with(sep) {
            out.push(&s[start..i]);
            i += sep.len();
            start = i;
            continue;
        }
        match bytes[i] {
            b'\\' => i += 1, // the next character is escaped
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        i += 1;
        while i < bytes.len() && !s.is_char_boundary(i) {
            i += 1;
        }
    }
    out.push(&s[start..]);
    out
}

/// Reads the inside of a `tabular`. None if it has something this editor
/// would lose (merged cells, partial rules, special columns…).
fn parse(spec: &str, body: &str) -> Option<Table> {
    let align: Vec<Align> = spec
        .chars()
        .filter(|c| !matches!(c, '|' | ' '))
        .map(|c| match c {
            'l' => Some(Align::Left),
            'c' => Some(Align::Center),
            'r' => Some(Align::Right),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let lines: Vec<&str> = body.lines().collect();
    let unsupported = ["\\multicolumn", "\\multirow", "\\cline", "\\cmidrule", "\\begin{", "\\rowcolor", "\\addlinespace", "\\["];
    if align.is_empty() || unsupported.iter().any(|u| body.contains(u)) || lines.iter().any(|l| crate::project::strip_comment(l).len() < l.trim_end().len()) {
        return None;
    }
    let booktabs = body.contains("\\toprule") || body.contains("\\midrule");
    let mut cells: Vec<Vec<String>> = Vec::new();
    let mut header = false;
    for part in split_top(body, "\\\\") {
        let mut text = part.trim();
        // Rules come before the row they follow in the source.
        while let Some(rest) = ["\\toprule", "\\midrule", "\\bottomrule", "\\hline"].iter().find_map(|r| text.strip_prefix(r)) {
            header |= cells.len() == 1;
            text = rest.trim_start();
        }
        if text.is_empty() {
            continue;
        }
        if text.starts_with('[') {
            return None; // extra space after a row
        }
        let mut row: Vec<String> = split_top(text, "&").iter().map(|c| c.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        if row.len() > align.len() {
            return None;
        }
        row.resize(align.len(), String::new());
        cells.push(row);
    }
    // A closing rule right after the only row is not a header.
    header &= cells.len() > 1;
    (!cells.is_empty()).then_some(Table { cells, align, header, booktabs })
}

pub enum Found {
    /// The table around the cursor and the bytes its `tabular` takes.
    Table(Table, Range<usize>),
    /// There is one, but too special to edit here.
    TooComplex,
    None,
}

/// The `tabular` around a position (in bytes). Being anywhere in its `table`
/// environment (on the caption, say) counts too.
pub fn table_at(text: &str, at: usize) -> Found {
    const BEGIN: &str = "\\begin{tabular}";
    const END: &str = "\\end{tabular}";
    let around = |start: usize, end: usize| (start..=end).contains(&at);
    for (start, _) in text.match_indices(BEGIN) {
        let Some(end) = text[start..].find(END).map(|e| start + e + END.len()) else { continue };
        let float = text[..start].rfind("\\begin{table").filter(|b| !text[*b..start].contains("\\end{table"));
        let float_end = text[end..].find("\\end{table").map(|e| end + e + 12);
        let inside = around(start, end) || matches!((float, float_end), (Some(a), Some(b)) if around(a, b));
        if !inside {
            continue;
        }
        let mut head = &text[start + BEGIN.len()..end - END.len()];
        if head.starts_with('[') {
            head = head.split_once(']').map_or(head, |(_, r)| r);
        }
        let parsed = head.trim_start().strip_prefix('{').and_then(|r| r.split_once('}')).and_then(|(spec, body)| parse(spec, body));
        return match parsed {
            Some(t) => Found::Table(t, start..end),
            None => Found::TooComplex,
        };
    }
    Found::None
}

/// Opens the editor; `on_done` gets the result.
pub fn show(parent: &impl IsA<gtk::Widget>, table: Table, editing: bool, on_done: impl Fn(Table) + 'static) {
    let state = Rc::new(RefCell::new(table));
    // Cell with the focus: rows and columns are added next to it.
    let at = Rc::new(Cell::new((0usize, 0usize)));
    let grid = gtk::Grid::builder().row_spacing(4).column_spacing(4).halign(gtk::Align::Start).css_classes(["table-grid"]).build();

    type Rebuild = Rc<RefCell<Option<Box<dyn Fn()>>>>;
    let rebuild: Rebuild = Rc::default();
    let refresh = {
        let r = rebuild.clone();
        move || {
            if let Some(f) = r.borrow().as_ref() {
                f();
            }
        }
    };
    let build = {
        let (grid, state, at, refresh) = (grid.downgrade(), state.clone(), at.clone(), refresh.clone());
        move || {
            let Some(grid) = grid.upgrade() else { return };
            while let Some(c) = grid.first_child() {
                grid.remove(&c);
            }
            let t = state.borrow().clone();
            for (c, align) in t.align.iter().enumerate() {
                let b = gtk::Button::builder().icon_name(align.icon()).tooltip_text(tr("Column alignment")).css_classes(["flat", "table-align"]).build();
                let (state, refresh) = (state.clone(), refresh.clone());
                b.connect_clicked(move |_| {
                    {
                        let mut t = state.borrow_mut();
                        let i = Align::ALL.iter().position(|a| *a == t.align[c]).unwrap_or(0);
                        t.align[c] = Align::ALL[(i + 1) % 3];
                    }
                    let refresh = refresh.clone();
                    glib::idle_add_local_once(refresh);
                });
                grid.attach(&b, c as i32, 0, 1, 1);
            }
            for (r, row) in t.cells.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    let e = gtk::Entry::builder().text(cell).xalign(t.align[c].xalign()).width_chars(12).build();
                    if r == 0 && t.header {
                        e.add_css_class("table-header");
                    }
                    let state = state.clone();
                    e.connect_changed(move |e| {
                        if let Some(cell) = state.borrow_mut().cells.get_mut(r).and_then(|x| x.get_mut(c)) {
                            *cell = e.text().to_string();
                        }
                    });
                    let focus = gtk::EventControllerFocus::new();
                    let at = at.clone();
                    focus.connect_enter(move |_| at.set((r, c)));
                    e.add_controller(focus);
                    // Enter goes down a cell, like in a spreadsheet.
                    let g = grid.downgrade();
                    e.connect_activate(move |_| {
                        if let Some(next) = g.upgrade().and_then(|g| g.child_at(c as i32, r as i32 + 2)) {
                            next.grab_focus();
                        }
                    });
                    grid.attach(&e, c as i32, r as i32 + 1, 1, 1);
                }
            }
            let (r, c) = at.get();
            let (r, c) = (r.min(t.cells.len() - 1), c.min(t.align.len() - 1));
            if let Some(w) = grid.child_at(c as i32, r as i32 + 1) {
                w.grab_focus();
            }
        }
    };
    build();
    *rebuild.borrow_mut() = Some(Box::new(build));

    let bar = gtk::Box::builder().spacing(6).build();
    let ops: [(&str, &str, fn(&mut Table, usize, usize) -> (usize, usize)); 4] = [
        ("rx-row-add-symbolic", tr("Add a row below"), |t, r, c| {
            t.add_row(r + 1);
            (r + 1, c)
        }),
        ("rx-col-add-symbolic", tr("Add a column to the right"), |t, r, c| {
            t.add_col(c + 1);
            (r, c + 1)
        }),
        ("rx-row-remove-symbolic", tr("Remove this row"), |t, r, c| {
            t.remove_row(r);
            (r.min(t.cells.len() - 1), c)
        }),
        ("rx-col-remove-symbolic", tr("Remove this column"), |t, r, c| {
            t.remove_col(c);
            (r, c.min(t.align.len() - 1))
        }),
    ];
    for (icon, tip, op) in ops {
        let b = gtk::Button::builder().icon_name(icon).tooltip_text(tip).focus_on_click(false).css_classes(["flat"]).build();
        let (state, at, refresh) = (state.clone(), at.clone(), refresh.clone());
        b.connect_clicked(move |_| {
            let (r, c) = at.get();
            let next = op(&mut state.borrow_mut(), r, c);
            at.set(next);
            refresh();
        });
        bar.append(&b);
    }
    bar.append(&gtk::Box::builder().hexpand(true).build());
    let header = gtk::CheckButton::builder().label(tr("First row is a header")).active(state.borrow().header).build();
    let (s, r) = (state.clone(), refresh.clone());
    header.connect_toggled(move |b| {
        s.borrow_mut().header = b.is_active();
        r();
    });
    bar.append(&header);

    let hint = gtk::Label::builder().label(tr("Cells are LaTeX: $x^2$ and \\textbf{…} work. Tab moves to the next cell, Enter to the one below.")).xalign(0.0).wrap(true).css_classes(["dim-label", "caption"]).build();
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_start(18).margin_end(18).margin_top(6).margin_bottom(18).build();
    content.append(&bar);
    content.append(&gtk::ScrolledWindow::builder().child(&grid).min_content_height(260).propagate_natural_height(true).max_content_height(520).vexpand(true).build());
    content.append(&hint);

    let done = gtk::Button::builder().label(if editing { tr("Update") } else { tr("Insert") }).css_classes(["suggested-action"]).build();
    let top = adw::HeaderBar::builder().show_end_title_buttons(false).build();
    let cancel = gtk::Button::builder().label(tr("Cancel")).build();
    top.pack_start(&cancel);
    top.pack_end(&done);
    let toolbar = adw::ToolbarView::builder().content(&content).build();
    toolbar.add_top_bar(&top);
    let dialog = adw::Dialog::builder().title(if editing { tr("Edit table") } else { tr("New table") }).content_width(720).child(&toolbar).build();
    let d = dialog.downgrade();
    cancel.connect_clicked(move |_| _ = d.upgrade().map(|d| d.close()));
    let d = dialog.downgrade();
    done.connect_clicked(move |_| {
        if let Some(d) = d.upgrade() {
            d.close();
        }
        let mut table = state.borrow().clone();
        // Rows left empty at the end were never meant to be there.
        let empty = |row: &Vec<String>| row.iter().all(|c| c.trim().is_empty());
        if table.cells.iter().any(|r| !empty(r)) {
            while table.cells.last().is_some_and(empty) {
                table.cells.pop();
            }
        }
        on_done(table);
    });
    // The closure that rebuilds the grid holds itself through `rebuild`.
    dialog.connect_closed(move |_| _ = rebuild.borrow_mut().take());
    dialog.present(Some(parent));
    // Ready to type in the first cell.
    if let Some(cell) = grid.child_at(0, 1) {
        cell.grab_focus();
        dialog.set_focus(Some(&cell));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "x\n\\begin{table}\n  \\caption{Results}\n  \\begin{tabular}{l|cr}\n    \\toprule\n    Model & A \\& B & \\textbf{x & y} \\\\\n    \\midrule\n    Ours & 1 & 2 \\\\\n    Base & & 3 \\\\\n    \\bottomrule\n  \\end{tabular}\n\\end{table}\ny";

    #[test]
    fn reads_and_writes_back() {
        let Found::Table(t, range) = table_at(DOC, DOC.find("Results").unwrap()) else { panic!("not found") };
        assert_eq!(t.align, [Align::Left, Align::Center, Align::Right]);
        assert_eq!(t.cells[0], ["Model", "A \\& B", "\\textbf{x & y}"]);
        assert_eq!(t.cells[2], ["Base", "", "3"]);
        assert!(t.header && t.booktabs && t.cells.len() == 3);
        let new = t.to_latex("  ");
        // What it writes reads back the same.
        let doc = format!("{}{new}{}", &DOC[..range.start], &DOC[range.end..]);
        let Found::Table(again, _) = table_at(&doc, range.start) else { panic!("{doc}") };
        assert_eq!(again, t);
        assert!(new.contains("Ours  & 1") && new.contains("\\midrule"), "{new}");
    }

    #[test]
    fn leaves_special_tables_alone() {
        let doc = "\\begin{tabular}{lp{3cm}}a & b \\\\\\end{tabular}";
        assert!(matches!(table_at(doc, 20), Found::TooComplex));
        let doc = "\\begin{tabular}{ll}\\multicolumn{2}{c}{a} \\\\\\end{tabular}";
        assert!(matches!(table_at(doc, 20), Found::TooComplex));
        let doc = "\\begin{tabular}{ll}a & b \\\\ % note\n c & d\\end{tabular}";
        assert!(matches!(table_at(doc, 20), Found::TooComplex));
        assert!(matches!(table_at(DOC, 0), Found::None));
    }

    #[test]
    fn rows_and_columns() {
        let mut t = Table::empty(2, 2, true);
        t.add_col(1);
        t.add_row(2);
        assert!(t.cells.len() == 3 && t.cells.iter().all(|r| r.len() == 3));
        t.remove_col(0);
        t.remove_col(0);
        t.remove_col(0);
        assert_eq!(t.align.len(), 1, "the last column stays");
    }
}
