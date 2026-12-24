//! Find and replace in the open file: options, a match counter and an
//! optional second row to replace.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use sourceview5::prelude::*;

use crate::i18n::{tr, trf};

pub struct FindBar {
    pub widget: gtk::Revealer,
    entry: gtk::Entry,
    replace_entry: gtk::Entry,
    replace_row: gtk::Box,
    count: gtk::Label,
    buttons: gtk::Box,
    settings: sourceview5::SearchSettings,
    /// The search in the current tab.
    target: RefCell<Option<(sourceview5::SearchContext, sourceview5::View)>>,
}

impl FindBar {
    pub fn new() -> Rc<FindBar> {
        let settings = sourceview5::SearchSettings::builder().wrap_around(true).case_sensitive(false).build();
        let entry = gtk::Entry::builder().placeholder_text(tr("Find")).primary_icon_name("rx-search-symbolic").hexpand(true).width_chars(10).build();
        let count = gtk::Label::builder().css_classes(["find-count", "numeric"]).build();
        let toggle = |label: &str, tip: &str| gtk::ToggleButton::builder().label(label).tooltip_text(tip).css_classes(["flat", "search-option"]).build();
        let (case, word, regex) = (toggle("Aa", tr("Match case")), toggle("ab|", tr("Whole word")), toggle(".*", tr("Regular expression")));
        case.bind_property("active", &settings, "case-sensitive").build();
        word.bind_property("active", &settings, "at-word-boundaries").build();
        regex.bind_property("active", &settings, "regex-enabled").build();
        let icon = |name: &str, tip: &str| gtk::Button::builder().icon_name(name).tooltip_text(tip).css_classes(["flat"]).build();
        let (prev, next, close) = (icon("rx-up-symbolic", tr("Previous (Shift+Enter)")), icon("rx-down-symbolic", tr("Next (Enter)")), icon("rx-close-symbolic", tr("Close (Esc)")));
        let row = gtk::Box::builder().spacing(4).build();
        let options = gtk::Box::builder().spacing(1).build();
        for t in [&case, &word, &regex] {
            options.append(t);
        }
        row.append(&entry);
        row.append(&count);
        row.append(&options);
        let buttons = gtk::Box::builder().spacing(1).build();
        buttons.append(&prev);
        buttons.append(&next);
        row.append(&buttons);
        row.append(&close);

        let replace_entry = gtk::Entry::builder().placeholder_text(tr("Replace with")).primary_icon_name("rx-replace-symbolic").hexpand(true).width_chars(10).build();
        let one = gtk::Button::builder().label(tr("Replace")).build();
        let all = gtk::Button::builder().label(tr("All")).tooltip_text(tr("Replace all in this file")).build();
        let replace_row = gtk::Box::builder().spacing(6).build();
        replace_row.append(&replace_entry);
        replace_row.append(&one);
        replace_row.append(&all);

        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).css_classes(["find-bar"]).build();
        content.append(&row);
        content.append(&replace_row);
        let widget = gtk::Revealer::builder().child(&content).transition_type(gtk::RevealerTransitionType::SlideDown).transition_duration(140).build();

        let this = Rc::new(FindBar { widget, entry, replace_entry, replace_row, count, buttons, settings, target: RefCell::default() });

        let weak = Rc::downgrade(&this);
        this.entry.connect_changed(move |e| {
            let Some(this) = weak.upgrade() else { return };
            let text = e.text();
            this.settings.set_search_text((!text.is_empty()).then_some(text.as_str()));
            this.step(true, true);
        });
        for t in [case, word, regex] {
            let weak = Rc::downgrade(&this);
            t.connect_toggled(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.step(true, true);
                }
            });
        }
        let on = |button: &gtk::Button, f: fn(&FindBar)| {
            let weak = Rc::downgrade(&this);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    f(&this);
                }
            });
        };
        on(&prev, |t| t.step(false, false));
        on(&next, |t| t.step(true, false));
        on(&close, |t| t.close());
        on(&one, |t| t.replace_one());
        on(&all, |t| t.replace_all());
        for e in [&this.entry, &this.replace_entry] {
            let keys = gtk::EventControllerKey::new();
            keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            let weak = Rc::downgrade(&this);
            let is_replace = *e == this.replace_entry;
            keys.connect_key_pressed(move |_, key, _, state| {
                let Some(this) = weak.upgrade() else { return glib::Propagation::Proceed };
                match key {
                    gdk::Key::Escape => this.close(),
                    gdk::Key::Return | gdk::Key::KP_Enter if is_replace => this.replace_one(),
                    gdk::Key::Return | gdk::Key::KP_Enter => this.step(!state.contains(gdk::ModifierType::SHIFT_MASK), false),
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            });
            e.add_controller(keys);
        }
        this
    }

    /// Follows the selected tab.
    pub fn attach(self: &Rc<Self>, view: Option<sourceview5::View>) {
        let target = view.and_then(|v| {
            let ctx = sourceview5::SearchContext::new(&v.buffer().downcast::<sourceview5::Buffer>().ok()?, Some(&self.settings));
            ctx.set_highlight(self.widget.reveals_child());
            let weak = Rc::downgrade(self);
            ctx.connect_occurrences_count_notify(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.update_count();
                }
            });
            Some((ctx, v))
        });
        *self.target.borrow_mut() = target;
        self.update_count();
    }

    pub fn open(&self, replace: bool) {
        if let Some((ctx, view)) = self.target.borrow().as_ref() {
            ctx.set_highlight(true);
            let buffer = view.buffer();
            // What is selected is what one wants to find.
            if let Some((s, e)) = buffer.selection_bounds()
                && s.line() == e.line()
            {
                self.entry.set_text(&buffer.text(&s, &e, true));
            }
        }
        self.replace_row.set_visible(replace);
        self.widget.set_reveal_child(true);
        self.entry.grab_focus();
        self.update_count();
    }

    pub fn close(&self) {
        self.widget.set_reveal_child(false);
        if let Some((ctx, view)) = self.target.borrow().as_ref() {
            ctx.set_highlight(false);
            view.grab_focus();
        }
    }

    fn step(&self, forward: bool, keep_current: bool) {
        if let Some((ctx, view)) = self.target.borrow().as_ref() {
            let buffer = view.buffer();
            let insert = buffer.iter_at_mark(&buffer.get_insert());
            let (start, end) = buffer.selection_bounds().unwrap_or((insert, insert));
            let found = if forward { ctx.forward(if keep_current { &start } else { &end }) } else { ctx.backward(&start) };
            if let Some((mut s, e, _)) = found {
                buffer.select_range(&s, &e);
                view.scroll_to_iter(&mut s, 0.15, false, 0.0, 0.0);
            }
        }
        self.update_count();
    }

    /// "3 of 12", or red when there is nothing.
    fn update_count(&self) {
        let mut text = String::new();
        let mut none = false;
        if let Some((ctx, view)) = self.target.borrow().as_ref()
            && !self.entry.text().is_empty()
        {
            let total = ctx.occurrences_count();
            none = total == 0;
            if none {
                text = tr("No results").into();
            } else if total > 0 {
                let buffer = view.buffer();
                let at = buffer.selection_bounds().map_or(0, |(s, e)| ctx.occurrence_position(&s, &e));
                text = if at > 0 { trf("{} of {}", &[&at, &total]) } else { total.to_string() };
            }
        }
        if none {
            self.entry.add_css_class("error");
        } else {
            self.entry.remove_css_class("error");
        }
        self.count.set_label(&text);
        self.count.set_visible(!text.is_empty());
        self.buttons.set_sensitive(!none);
    }

    fn replace_one(&self) {
        if let Some((ctx, view)) = self.target.borrow().as_ref()
            && let Some((mut s, mut e)) = view.buffer().selection_bounds()
            && ctx.occurrence_position(&s, &e) > 0
        {
            let _ = ctx.replace(&mut s, &mut e, &self.replace_entry.text());
        }
        self.step(true, false);
    }

    fn replace_all(&self) {
        if let Some((ctx, _)) = self.target.borrow().as_ref() {
            let _ = ctx.replace_all(&self.replace_entry.text());
        }
        self.update_count();
    }
}
