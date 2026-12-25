//! Welcome screen: go back to a recent project (left) or start something new
//! from a template (right).

use super::*;
use crate::templates::TEMPLATES;
use crate::ui::{self, Item};

pub(super) fn show_welcome(app: &adw::Application) {
    if let Some(w) = WELCOME.with(|w| w.borrow().clone()).and_then(|w| w.upgrade()) {
        w.present();
        return;
    }
    let window = adw::ApplicationWindow::builder().application(app).title("rutex").default_width(980).default_height(640).width_request(480).height_request(420).build();

    // --- Left: name and recent projects ---
    let hero = gtk::Box::builder().spacing(12).css_classes(["welcome-hero"]).build();
    hero.append(&gtk::Image::builder().icon_name("dev.fran.Rutex").pixel_size(48).build());
    let titles = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).build();
    titles.append(&gtk::Label::builder().label("rutex").xalign(0.0).css_classes(["title-2"]).build());
    titles.append(&gtk::Label::builder().label(trf("Version {}", &[&env!("CARGO_PKG_VERSION")])).xalign(0.0).css_classes(["dim-label", "caption"]).build());
    hero.append(&titles);

    let recent = gtk::ListBox::builder().css_classes(["navigation-sidebar", "recent-list"]).selection_mode(gtk::SelectionMode::None).build();
    recent.set_placeholder(Some(&gtk::Label::builder().label(tr("Projects you open will show up here")).wrap(true).justify(gtk::Justification::Center).css_classes(["dim-label", "caption"]).margin_top(30).margin_start(20).margin_end(20).build()));
    let paths: Rc<RefCell<Vec<PathBuf>>> = Rc::new(RefCell::new(config::get().recent));
    for path in paths.borrow().iter() {
        let row = gtk::Box::builder().spacing(10).build();
        row.append(&gtk::Image::builder().icon_name("rx-folder-symbolic").css_classes(["menu-icon"]).build());
        let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).valign(gtk::Align::Center).build();
        text.append(&gtk::Label::builder().label(path.file_name().unwrap_or_default().to_string_lossy()).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build());
        text.append(&gtk::Label::builder().label(path.parent().map(tilde).unwrap_or_default()).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Start).css_classes(["menu-detail"]).build());
        row.append(&text);
        let forget = gtk::Button::builder().icon_name("rx-close-symbolic").valign(gtk::Align::Center).tooltip_text(tr("Remove from this list")).css_classes(["flat", "forget"]).build();
        let (p, list, all, r) = (path.clone(), recent.downgrade(), paths.clone(), row.downgrade());
        forget.connect_clicked(move |_| {
            config::update(|c| c.recent.retain(|x| *x != p));
            all.borrow_mut().retain(|x| *x != p);
            if let (Some(list), Some(row)) = (list.upgrade(), r.upgrade().and_then(|r| r.parent())) {
                list.remove(&row);
            }
        });
        row.append(&forget);
        recent.append(&row);
    }
    let (a, all) = (app.clone(), paths.clone());
    recent.connect_row_activated(move |_, row| {
        let path = all.borrow().get(row.index() as usize).cloned();
        if let Some(p) = path {
            open_project(&a, &p, false);
        }
    });

    let open = gtk::Button::builder().child(&adw::ButtonContent::builder().icon_name("rx-folder-open-symbolic").label(tr("Open a folder…")).build()).css_classes(["welcome-open"]).build();
    let (a, w) = (app.clone(), window.downgrade());
    open.connect_clicked(move |_| pick_folder(&a, w.upgrade().map(|w| w.upcast()).as_ref(), false));

    let side = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    side.append(&hero);
    side.append(&gtk::Label::builder().label(tr("Recent")).xalign(0.0).css_classes(["menu-header", "recent-title"]).build());
    side.append(&gtk::ScrolledWindow::builder().child(&recent).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build());
    side.append(&open);
    let left = adw::ToolbarView::builder().content(&side).css_classes(["rutex-sidebar"]).build();
    left.add_top_bar(&adw::HeaderBar::builder().show_title(false).build());

    // --- Right: templates ---
    let grid = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(true).min_children_per_line(1).max_children_per_line(3).column_spacing(12).row_spacing(12).valign(gtk::Align::Start).build();
    let card = |icon: &str, title: &str, text: &str| {
        let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
        b.append(&gtk::Image::builder().icon_name(icon).pixel_size(22).halign(gtk::Align::Start).margin_bottom(8).css_classes(["accent"]).build());
        b.append(&gtk::Label::builder().label(title).xalign(0.0).css_classes(["heading"]).build());
        b.append(&gtk::Label::builder().label(text).xalign(0.0).yalign(0.0).vexpand(true).wrap(true).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).width_chars(16).max_width_chars(20).css_classes(["dim-label", "caption"]).build());
        gtk::Button::builder().child(&b).css_classes(["welcome-card"]).build()
    };
    for (i, t) in TEMPLATES.iter().enumerate() {
        let b = card(t.icon, tr(t.name), tr(t.description));
        let (a, w) = (app.clone(), window.downgrade());
        b.connect_clicked(move |_| {
            let Some(w) = w.upgrade() else { return };
            let a = a.clone();
            newproject::show(&w, i, move |root| open_project(&a, &root, false));
        });
        grid.insert(&b, -1);
    }
    let demo = card("rx-demo-symbolic", tr("See an example"), tr("A finished document with figures, plots and a bibliography, to look around"));
    demo.set_action_name(Some("app.open-demo"));
    grid.insert(&demo, -1);

    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).margin_top(4).margin_bottom(28).margin_start(32).margin_end(32).build();
    content.append(&gtk::Label::builder().label(tr("Start something new")).xalign(0.0).css_classes(["title-3"]).build());
    content.append(&gtk::Label::builder().label(tr("Pick a template: it is ready to compile and you can change everything later")).xalign(0.0).wrap(true).css_classes(["dim-label"]).margin_bottom(16).build());
    content.append(&grid);
    let header = adw::HeaderBar::builder().show_title(false).build();
    let menu = gtk::MenuButton::builder().icon_name("rx-menu-symbolic").primary(true).tooltip_text(tr("Main menu")).css_classes(["flat"]).build();
    ui::attach_menu(&menu, || {
        vec![
            Item::Sub { icon: "rx-palette-symbolic", label: tr("Theme").into(), items: menus::theme_items() },
            Item::Separator,
            Item::Cmd("app.preferences"),
            Item::Cmd("app.shortcuts"),
            Item::Cmd("app.about"),
        ]
    });
    header.pack_end(&menu);
    let right = adw::ToolbarView::builder().content(&gtk::ScrolledWindow::builder().child(&content).hscrollbar_policy(gtk::PolicyType::Never).build()).build();
    right.add_top_bar(&header);
    right.add_bottom_bar(&latex::bar());

    let split = adw::OverlaySplitView::builder().sidebar(&left).content(&right).min_sidebar_width(260.0).max_sidebar_width(300.0).sidebar_width_fraction(0.3).build();
    window.set_content(Some(&split));

    WELCOME.with(|w| *w.borrow_mut() = Some(window.downgrade()));
    window.present();
}
