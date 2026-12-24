//! Formatting toolbar above the text, for the things people look for with the
//! mouse. Every button is an action of the command table, so the palette and
//! the shortcuts reach the same code (keys.rs).

use gtk::prelude::*;

use crate::i18n::tr;
use crate::ui::{self, Item};

pub fn build() -> gtk::ScrolledWindow {
    let row = gtk::Box::builder().spacing(1).css_classes(["format-bar"]).build();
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
    for (i, group) in groups.iter().enumerate() {
        if i > 0 {
            row.append(&sep());
        }
        for action in *group {
            row.append(&ui::command_button(action));
        }
    }
    // Scrolls sideways instead of forcing a minimum width on the editor.
    let scroller = gtk::ScrolledWindow::builder()
        .child(&row)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .hscrollbar_policy(gtk::PolicyType::External)
        .css_classes(["format-bar-scroller"])
        .build();
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    let s = scroller.downgrade();
    wheel.connect_scroll(move |_, dx, dy| {
        if let Some(s) = s.upgrade() {
            let adj = s.hadjustment();
            adj.set_value(adj.value() + (dx + dy) * 40.0);
        }
        gtk::glib::Propagation::Stop
    });
    scroller.add_controller(wheel);
    scroller
}
