//! Reusable interface pieces. Menus are our own popovers instead of
//! `GtkPopoverMenu`: rows with an icon and the shortcut, check marks taken from
//! the action's state, and submenus that slide in place.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::commands;
use crate::i18n::tr;

pub enum Item {
    /// An entry of the command table, with its usual label.
    Cmd(&'static str),
    Action { icon: &'static str, label: String, detail: Option<String>, key: Option<String>, action: String, target: Option<glib::Variant>, danger: bool },
    Sub { icon: &'static str, label: String, items: Vec<Item> },
    Header(String),
    Separator,
}

impl Item {
    pub fn action(icon: &'static str, label: impl Into<String>, action: &str, target: &str) -> Item {
        Item::Action { icon, label: label.into(), detail: None, key: None, action: action.into(), target: Some(target.to_variant()), danger: false }
    }

    pub fn danger(icon: &'static str, label: impl Into<String>, action: &str, target: &str) -> Item {
        Item::Action { icon, label: label.into(), detail: None, key: None, action: action.into(), target: Some(target.to_variant()), danger: true }
    }
}

/// Whether an action can run now, and its state.
fn action_info(widget: &gtk::Widget, name: &str) -> (bool, Option<glib::Variant>) {
    let Some((prefix, short)) = name.split_once('.') else { return (true, None) };
    let action = match prefix {
        "app" => gio::Application::default().and_then(|a| a.lookup_action(short)),
        "win" => widget.root().and_downcast::<gtk::ApplicationWindow>().and_then(|w| w.lookup_action(short)),
        _ => None,
    };
    match action {
        Some(a) => (a.is_enabled(), a.state()),
        // `window.close`, or a window without that action (the welcome screen).
        None => (prefix != "win", None),
    }
}

struct Row<'a> {
    icon: &'a str,
    label: &'a str,
    detail: Option<&'a str>,
    key: Option<String>,
    checked: Option<bool>,
    arrow: bool,
}

fn row_content(r: Row) -> gtk::Box {
    let row = gtk::Box::builder().spacing(10).build();
    row.append(&gtk::Image::builder().icon_name(r.icon).css_classes(["menu-icon"]).build());
    let label = gtk::Label::builder().label(r.label).xalign(0.0).hexpand(true).build();
    match r.detail {
        Some(d) => {
            let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).build();
            col.append(&label);
            col.append(&gtk::Label::builder().label(d).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).max_width_chars(34).css_classes(["menu-detail"]).build());
            row.append(&col);
        }
        None => row.append(&label),
    }
    if r.checked == Some(true) {
        row.append(&gtk::Image::builder().icon_name("rx-check-symbolic").css_classes(["menu-check"]).build());
    }
    if let Some(k) = r.key {
        row.append(&gtk::Label::builder().label(k).css_classes(["menu-key"]).build());
    }
    if r.arrow {
        row.append(&gtk::Image::builder().icon_name("rx-right-symbolic").css_classes(["menu-arrow"]).build());
    }
    row
}

fn page(list: &gtk::Box, popover: &gtk::Popover, stack: &gtk::Stack, anchor: &gtk::Widget, items: Vec<Item>, back: Option<&str>) {
    if let Some(title) = back {
        let row = gtk::Box::builder().spacing(8).build();
        row.append(&gtk::Image::builder().icon_name("rx-left-symbolic").css_classes(["menu-arrow"]).build());
        row.append(&gtk::Label::builder().label(title).xalign(0.0).css_classes(["heading"]).build());
        let b = gtk::Button::builder().child(&row).css_classes(["flat", "menu-item", "menu-back"]).build();
        let s = stack.downgrade();
        b.connect_clicked(move |_| {
            if let Some(s) = s.upgrade() {
                s.set_visible_child_name("root");
            }
        });
        list.append(&b);
    }
    let run = |action: String, target: Option<glib::Variant>, content: gtk::Box, danger: bool| {
        let b = gtk::Button::builder().child(&content).css_classes(["flat", "menu-item"]).build();
        if danger {
            b.add_css_class("destructive");
        }
        b.set_sensitive(action_info(anchor, &action).0);
        let (pop, anchor) = (popover.downgrade(), anchor.downgrade());
        b.connect_clicked(move |_| {
            if let Some(p) = pop.upgrade() {
                p.popdown();
            }
            // After the popover has given the focus back: the action may open
            // a dialog that takes it.
            let (anchor, action, target) = (anchor.clone(), action.clone(), target.clone());
            glib::idle_add_local_once(move || {
                if let Some(a) = anchor.upgrade() {
                    let _ = a.activate_action(&action, target.as_ref());
                }
            });
        });
        b
    };
    // A check mark for on/off actions, and for the chosen value of the rest.
    let checked = |action: &str, target: Option<&glib::Variant>| {
        let state = action_info(anchor, action).1?;
        Some(match (state.get::<bool>(), target) {
            (Some(on), _) => on,
            (None, Some(t)) => state == *t,
            _ => false,
        })
    };
    for item in items {
        match item {
            Item::Separator => list.append(&gtk::Separator::new(gtk::Orientation::Horizontal)),
            Item::Header(text) => list.append(&gtk::Label::builder().label(text).xalign(0.0).css_classes(["menu-header"]).build()),
            Item::Cmd(action) => {
                let Some(cmd) = commands::find(action) else { continue };
                let content = row_content(Row { icon: cmd.icon, label: tr(cmd.label), detail: None, key: commands::key_label(action), checked: checked(action, None), arrow: false });
                list.append(&run(action.to_string(), None, content, false));
            }
            Item::Action { icon, label, detail, key, action, target, danger } => {
                let content = row_content(Row { icon, label: &label, detail: detail.as_deref(), key, checked: checked(&action, target.as_ref()), arrow: false });
                list.append(&run(action, target, content, danger));
            }
            Item::Sub { icon, label, items } => {
                let content = row_content(Row { icon, label: &label, detail: None, key: None, checked: None, arrow: true });
                let b = gtk::Button::builder().child(&content).css_classes(["flat", "menu-item"]).build();
                let sub = column();
                stack.add_named(&sub, Some(&label));
                page(&sub, popover, stack, anchor, items, Some(&label));
                let s = stack.downgrade();
                b.connect_clicked(move |_| {
                    if let Some(s) = s.upgrade() {
                        s.set_visible_child_name(&label);
                    }
                });
                list.append(&b);
            }
        }
    }
}

fn column() -> gtk::Box {
    gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(1).build()
}

fn fill(popover: &gtk::Popover, anchor: &gtk::Widget, items: Vec<Item>) {
    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::SlideLeftRight).transition_duration(160).vhomogeneous(false).hhomogeneous(false).interpolate_size(true).build();
    let root = column();
    stack.add_named(&root, Some("root"));
    page(&root, popover, &stack, anchor, items, None);
    stack.set_visible_child_name("root");
    let scroller = gtk::ScrolledWindow::builder().child(&stack).propagate_natural_height(true).propagate_natural_width(true).max_content_height(620).hscrollbar_policy(gtk::PolicyType::Never).build();
    popover.set_child(Some(&scroller));
}

/// Attaches a menu to a button. `items` runs every time it opens, so labels,
/// check marks and recent files are always current.
pub fn attach_menu(button: &gtk::MenuButton, items: impl Fn() -> Vec<Item> + 'static) {
    let popover = gtk::Popover::builder().css_classes(["rx-menu"]).has_arrow(false).build();
    button.set_popover(Some(&popover));
    button.set_focus_on_click(false);
    let before: Rc<RefCell<Option<glib::WeakRef<gtk::Widget>>>> = Rc::default();
    let b = before.clone();
    // Closing the menu gives the focus back to the text, not to the button.
    popover.connect_closed(move |p| {
        if let Some(button) = p.parent() {
            button.set_has_tooltip(button.tooltip_text().is_some());
        }
        let (previous, p) = (b.borrow_mut().take().and_then(|w| w.upgrade()), p.downgrade());
        glib::idle_add_local_once(move || {
            let Some(p) = p.upgrade() else { return };
            let button = p.parent();
            let now = p.root().and_then(|r| r.focus());
            let on_button = now.is_none() || button.is_some_and(|b| now.as_ref().is_some_and(|n| *n == b || n.is_ancestor(&b)));
            if let Some(w) = previous.filter(|_| on_button) {
                w.grab_focus();
            }
        });
    });
    button.set_create_popup_func(move |b| {
        let Some(popover) = b.popover() else { return };
        // Or it would cover the first entries.
        b.set_has_tooltip(false);
        if !popover.is_visible() {
            *before.borrow_mut() = b.root().and_then(|r| r.focus()).filter(|f| !f.is_ancestor(b)).map(|f| f.downgrade());
        }
        fill(&popover, b.upcast_ref(), items());
    });
}

/// Context menu at a point of `parent`.
pub fn context_menu(parent: &impl IsA<gtk::Widget>, x: f64, y: f64, items: Vec<Item>) {
    let parent = parent.as_ref();
    let popover = gtk::Popover::builder().has_arrow(false).halign(gtk::Align::Start).css_classes(["rx-menu"]).build();
    fill(&popover, parent, items);
    popover.set_parent(parent);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    // Soltar el popover cuando termina su animación de cierre.
    popover.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    popover.popup();
}

/// Removes the rows of a list but not its placeholder (`remove_all` takes both).
pub fn clear(list: &gtk::ListBox) {
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
}

/// A search entry's Escape is swallowed by the entry itself: close its dialog.
pub fn escape_closes(entry: &gtk::SearchEntry, dialog: &adw::Dialog) {
    use adw::prelude::AdwDialogExt;
    let d = dialog.downgrade();
    entry.connect_stop_search(move |_| {
        if let Some(d) = d.upgrade() {
            d.close();
        }
    });
}

/// Flat icon button bound to a command, with the shortcut in its tooltip.
pub fn command_button(action: &'static str) -> gtk::Button {
    let icon = commands::find(action).map_or("rx-question-symbolic", |c| c.icon);
    gtk::Button::builder().icon_name(icon).tooltip_text(commands::tooltip(action)).action_name(action).css_classes(["flat"]).build()
}
