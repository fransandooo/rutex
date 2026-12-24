//! Formatting toolbar above the text, for the things people look for with the
//! mouse. Every button is an action of the command table, so the palette and
//! the shortcuts reach the same code (keys.rs).

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;

use crate::i18n::tr;
use crate::ui::{self, Item};

pub fn build() -> gtk::Box {
    let row = gtk::Box::builder().spacing(1).build();
    let sep = || gtk::Separator::builder().orientation(gtk::Orientation::Vertical).css_classes(["bar-separator"]).build();

    let heading = gtk::MenuButton::builder()
        .child(&{
            let b = gtk::Box::builder().spacing(4).build();
            b.append(&gtk::Label::new(Some(tr("Heading"))));
            b.append(&gtk::Image::builder().icon_name("rx-chevron-down-symbolic").pixel_size(10).build());
            b
        })
        .tooltip_text(tr("Turn the line into a heading"))
        .css_classes(["flat", "bar-menu"])
        .build();
    ui::attach_menu(&heading, || {
        [("chapter", tr("Chapter")), ("section", tr("Section")), ("subsection", tr("Subsection")), ("subsubsection", tr("Subsubsection")), ("paragraph", tr("Paragraph"))]
            .into_iter()
            .map(|(cmd, label)| Item::action("rx-heading-symbolic", label, "win.heading", cmd))
            .chain([Item::Separator, Item::action("rx-close-symbolic", tr("Plain text"), "win.heading", "")])
            .collect()
    });
    row.append(&heading);
    row.append(&sep());
    let groups: &[&[&'static str]] = &[
        &["win.bold", "win.italic", "win.mono"],
        &["win.bullets", "win.numbers"],
        &["win.inline-math", "win.equation", "win.symbols"],
        &["win.insert-cite", "win.insert-ref", "win.insert-link"],
        &["win.insert-image", "win.insert-table", "win.insert-note"],
    ];
    let mut buttons: Vec<Vec<(&'static str, gtk::Button)>> = Vec::new();
    for (i, group) in groups.iter().enumerate() {
        if i > 0 {
            row.append(&sep());
        }
        let made: Vec<_> = group.iter().map(|action| (*action, ui::command_button(action))).collect();
        for (_, button) in &made {
            row.append(button);
        }
        buttons.push(made);
    }
    // Never forces a minimum width on the editor: what doesn't fit goes to the
    // menu at the end.
    let scroller = gtk::ScrolledWindow::builder()
        .child(&row)
        .hexpand(true)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .hscrollbar_policy(gtk::PolicyType::External)
        .build();
    let more = gtk::MenuButton::builder().icon_name("rx-more-symbolic").tooltip_text(tr("More")).valign(gtk::Align::Center).visible(false).css_classes(["flat", "bar-more"]).build();
    let bar = gtk::Box::builder().css_classes(["format-bar"]).build();
    bar.append(&scroller);
    bar.append(&more);

    let buttons = Rc::new(buttons);
    let hidden = buttons.clone();
    ui::attach_menu(&more, move || {
        let mut items = Vec::new();
        for group in hidden.iter() {
            let left: Vec<Item> = group.iter().filter(|(_, b)| !b.can_target()).map(|(action, _)| Item::Cmd(action)).collect();
            if !left.is_empty() && !items.is_empty() {
                items.push(Item::Separator);
            }
            items.extend(left);
        }
        items
    });

    // Changing widgets while GTK gives sizes makes it complain: afterwards.
    let queued = Rc::new(Cell::new(false));
    let refit = {
        let (row, more) = (row.downgrade(), more.downgrade());
        Rc::new(move |adj: &gtk::Adjustment| {
            if queued.replace(true) {
                return;
            }
            let (row, more, adj, queued) = (row.clone(), more.clone(), adj.clone(), queued.clone());
            gtk::glib::idle_add_local_once(move || {
                queued.set(false);
                let (Some(row), Some(more)) = (row.upgrade(), more.upgrade()) else { return };
                adj.set_value(0.0);
                let extra = if more.is_visible() { more.width() as f64 } else { 0.0 };
                more.set_visible(adj.upper() > adj.page_size() + extra + 0.5);
                let inside = |w: &gtk::Widget| w.compute_bounds(&row).is_none_or(|b| (b.x() + b.width()) as f64 <= adj.page_size() + 0.5);
                let mut child = row.first_child();
                while let Some(c) = child {
                    // A separator with nothing after it is not worth showing.
                    let fits = inside(&c) && (!c.is::<gtk::Separator>() || c.next_sibling().is_none_or(|n| inside(&n)));
                    c.set_opacity(if fits { 1.0 } else { 0.0 });
                    c.set_can_target(fits);
                    c.set_can_focus(fits);
                    child = c.next_sibling();
                }
            });
        })
    };
    let adj = scroller.hadjustment();
    let again = refit.clone();
    adj.connect_page_size_notify(move |a| again(a));
    adj.connect_upper_notify(move |a| refit(a));
    bar
}
