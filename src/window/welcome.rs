//! Welcome screen: start something new or go back to a recent project.

use super::*;

pub(super) fn show_welcome(app: &adw::Application) {
    if let Some(w) = WELCOME.with(|w| w.borrow().clone()).and_then(|w| w.upgrade()) {
        w.present();
        return;
    }
    let window = adw::ApplicationWindow::builder().application(app).title("rutex").default_width(720).default_height(680).build();

    // Cabecera con el logo.
    let logo = gtk::Image::builder().icon_name("dev.fran.Rutex").pixel_size(72).build();
    let title = gtk::Label::builder().label("rutex").xalign(0.0).css_classes(["title-1"]).build();
    let subtitle = gtk::Label::builder().label(tr("LaTeX editor with live compilation")).xalign(0.0).css_classes(["dim-label"]).build();
    let titles = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).spacing(2).build();
    titles.append(&title);
    titles.append(&subtitle);
    let hero = gtk::Box::builder().spacing(18).build();
    hero.append(&logo);
    hero.append(&titles);

    // Dos acciones grandes.
    let action_card = |icon: &str, heading: &str, detail: &str| {
        let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).margin_top(14).margin_bottom(14).margin_start(14).margin_end(14).build();
        b.append(&gtk::Image::builder().icon_name(icon).pixel_size(28).halign(gtk::Align::Start).css_classes(["accent"]).build());
        b.append(&gtk::Label::builder().label(heading).xalign(0.0).css_classes(["heading"]).build());
        b.append(&gtk::Label::builder().label(detail).xalign(0.0).wrap(true).css_classes(["dim-label", "caption"]).build());
        gtk::Button::builder().child(&b).hexpand(true).css_classes(["card", "welcome-action"]).build()
    };
    let new = action_card("document-new-symbolic", tr("New project"), tr("From a template: article, thesis, notes, slides…"));
    new.set_action_name(Some("app.new-project"));
    let open = action_card("folder-open-symbolic", tr("Open folder"), tr("A LaTeX project you already have"));
    let demo = action_card("starred-symbolic", tr("Try the demo"), tr("A complete project with figures, plots and a bibliography"));
    demo.set_action_name(Some("app.open-demo"));
    let actions = gtk::Box::builder().spacing(12).homogeneous(true).build();
    actions.append(&new);
    actions.append(&open);
    actions.append(&demo);

    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(28).margin_top(24).margin_bottom(32).margin_start(24).margin_end(24).build();
    content.append(&hero);
    content.append(&actions);

    let recent = config::get().recent;
    if !recent.is_empty() {
        let group = adw::PreferencesGroup::builder().title(tr("Recent")).build();
        for path in &recent {
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&path.file_name().unwrap_or_default().to_string_lossy()))
                .subtitle(glib::markup_escape_text(&tilde(path)))
                .activatable(true)
                .build();
            row.add_prefix(&gtk::Image::from_icon_name("folder-symbolic"));
            let forget = gtk::Button::builder().icon_name("window-close-symbolic").valign(gtk::Align::Center).tooltip_text(tr("Remove from recent")).css_classes(["flat", "circular"]).build();
            row.add_suffix(&forget);
            let (a, p) = (app.clone(), path.clone());
            row.connect_activated(move |_| open_project(&a, &p, false));
            let (p, r, g) = (path.clone(), row.clone(), group.clone());
            forget.connect_clicked(move |_| {
                config::update(|c| c.recent.retain(|x| *x != p));
                g.remove(&r);
            });
            group.add(&row);
        }
        content.append(&group);
    }
    content.append(&gtk::Label::builder().label(tr("Ctrl+, preferences  ·  Ctrl+? keyboard shortcuts")).css_classes(["dim-label", "caption"]).build());

    let clamp = adw::Clamp::builder().maximum_size(640).child(&content).build();
    let scroller = gtk::ScrolledWindow::builder().child(&clamp).hscrollbar_policy(gtk::PolicyType::Never).build();
    let header = adw::HeaderBar::builder().show_title(false).build();
    let menu = gio::Menu::new();
    menu.append_submenu(Some(tr("Theme")), &theme_menu());
    menu.append(Some(tr("Preferences")), Some("app.preferences"));
    menu.append(Some(tr("Keyboard shortcuts")), Some("app.shortcuts"));
    header.pack_end(&gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu).build());
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroller));
    window.set_content(Some(&toolbar));

    let (a, w) = (app.clone(), window.downgrade());
    open.connect_clicked(move |_| pick_folder(&a, w.upgrade().map(|w| w.upcast()).as_ref(), false));

    WELCOME.with(|w| *w.borrow_mut() = Some(window.downgrade()));
    window.present();
}
