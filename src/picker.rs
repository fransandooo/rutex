//! Dialog to choose one thing from a searchable list (a reference, a label…).

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};

pub struct Choice {
    pub icon: &'static str,
    pub title: String,
    pub detail: String,
    /// Shown at the end: the key that will be inserted.
    pub tag: String,
}

/// Every word typed has to appear somewhere in the row.
fn matches(c: &Choice, query: &str) -> bool {
    let all = format!("{} {} {}", c.title, c.detail, c.tag).to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| all.contains(w))
}

/// Two-line row, also used by the references panel.
pub fn row(c: &Choice) -> gtk::Box {
    let line = gtk::Box::builder().spacing(11).build();
    line.append(&gtk::Image::builder().icon_name(c.icon).css_classes(["menu-icon"]).build());
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).valign(gtk::Align::Center).build();
    text.append(&gtk::Label::builder().label(&c.title).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build());
    if !c.detail.is_empty() {
        text.append(&gtk::Label::builder().label(&c.detail).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["menu-detail"]).build());
    }
    line.append(&text);
    if !c.tag.is_empty() {
        line.append(&gtk::Label::builder().label(&c.tag).ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(22).css_classes(["menu-key"]).build());
    }
    line
}

pub fn show(parent: &impl IsA<gtk::Widget>, title: &str, hint: &str, empty: &str, choices: Vec<Choice>, on_pick: impl Fn(usize) + 'static) {
    let entry = gtk::Entry::builder().placeholder_text(hint).primary_icon_name("rx-search-symbolic").css_classes(["palette-entry"]).build();
    let list = gtk::ListBox::builder().css_classes(["palette-list"]).selection_mode(gtk::SelectionMode::Browse).build();
    list.set_placeholder(Some(&gtk::Label::builder().label(empty).wrap(true).justify(gtk::Justification::Center).css_classes(["dim-label"]).margin_top(28).margin_bottom(28).margin_start(24).margin_end(24).build()));
    for c in &choices {
        list.append(&row(c));
    }
    let scroller = gtk::ScrolledWindow::builder().child(&list).min_content_height(400).max_content_height(400).hscrollbar_policy(gtk::PolicyType::Never).build();
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["palette"]).build();
    content.append(&entry);
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&scroller);
    let dialog = adw::Dialog::builder().title(title).content_width(620).child(&content).css_classes(["palette-dialog"]).build();

    let choices = Rc::new(choices);
    let (c, e) = (choices.clone(), entry.downgrade());
    list.set_filter_func(move |row| e.upgrade().is_none_or(|e| c.get(row.index() as usize).is_some_and(|c| matches(c, &e.text()))));
    let visible = |l: &gtk::ListBox| {
        let mut rows = Vec::new();
        let mut i = 0;
        while let Some(r) = l.row_at_index(i) {
            if r.is_child_visible() {
                rows.push(r);
            }
            i += 1;
        }
        rows
    };
    list.select_row(list.row_at_index(0).as_ref());
    let l = list.clone();
    entry.connect_changed(move |_| {
        l.invalidate_filter();
        l.select_row(visible(&l).first());
    });
    let on_pick = Rc::new(on_pick);
    let d = dialog.downgrade();
    list.connect_row_activated(move |_, row| {
        if let Some(d) = d.upgrade() {
            d.close();
        }
        let (on_pick, i) = (on_pick.clone(), row.index() as usize);
        glib::idle_add_local_once(move || on_pick(i));
    });
    let l = list.clone();
    entry.connect_activate(move |_| {
        if let Some(r) = l.selected_row().filter(|r| r.is_child_visible()) {
            r.emit_activate();
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let l = list.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        let delta: i32 = match key {
            gdk::Key::Down => 1,
            gdk::Key::Up => -1,
            _ => return glib::Propagation::Proceed,
        };
        let rows = visible(&l);
        if !rows.is_empty() {
            let at = l.selected_row().and_then(|s| rows.iter().position(|r| *r == s)).unwrap_or(0) as i32;
            let row = &rows[(at + delta).rem_euclid(rows.len() as i32) as usize];
            l.select_row(Some(row));
            if let Some(b) = row.compute_bounds(&l) {
                scroller.vadjustment().clamp_page(b.y() as f64, (b.y() + b.height()) as f64);
            }
        }
        glib::Propagation::Stop
    });
    entry.add_controller(keys);
    dialog.set_focus(Some(&entry));
    dialog.present(Some(parent));
}
