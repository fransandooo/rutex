//! Preferences, keyboard shortcuts and "About". Every change applies at once.

use std::rc::Rc;

use adw::prelude::*;
use gtk::cairo;

use crate::commands::{self, Group};
use crate::config;
use crate::i18n::{tr, trf};
use crate::tex;
use crate::window::{latex, update};
use crate::theme::Palette;

/// Qué ha cambiado, para que la ventana lo aplique en caliente.
pub enum Change {
    Language,
    Spelling,
    Theme,
    Font,
    Wrap(bool),
    Autopairs(bool),
    Vim(bool),
    Toolbar,
    PdfDark,
    Autocompile,
}

type OnChange = Rc<dyn Fn(Change)>;

fn switch(title: &str, subtitle: &str, active: bool, on: impl Fn(bool) + 'static) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder().title(title).subtitle(subtitle).active(active).build();
    row.connect_active_notify(move |r| on(r.is_active()));
    row
}

fn group(title: &str, rows: &[&gtk::Widget]) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::builder().title(title).build();
    for r in rows {
        g.add(*r);
    }
    g
}

fn page(title: &str, icon: &str, groups: &[&adw::PreferencesGroup]) -> adw::PreferencesPage {
    let p = adw::PreferencesPage::builder().title(title).icon_name(icon).build();
    for g in groups {
        p.add(*g);
    }
    p
}

/// A tiny window in the colors of a theme: sidebar, some code and a page.
fn preview(palette: Option<Palette>) -> gtk::DrawingArea {
    let da = gtk::DrawingArea::builder().content_width(116).content_height(72).build();
    da.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        let r = 8.0;
        cr.new_sub_path();
        for (x, y, a) in [(w - r, r, -0.5), (w - r, h - r, 0.0), (r, h - r, 0.5), (r, r, 1.0)] {
            cr.arc(x, y, r, a * std::f64::consts::PI, (a + 0.5) * std::f64::consts::PI);
        }
        cr.close_path();
        cr.clip();
        let paint = |p: &Palette| {
            let set = |hex: &str| {
                if let Ok(c) = gtk::gdk::RGBA::parse(hex) {
                    cr.set_source_rgb(c.red() as f64, c.green() as f64, c.blue() as f64);
                }
            };
            let rect = |hex: &str, x: f64, y: f64, w: f64, h: f64| {
                set(hex);
                cr.rectangle(x, y, w, h);
                cr.fill().ok();
            };
            rect(&p.bg, 0.0, 0.0, w, h);
            rect(&p.dark_bg, 0.0, 0.0, 30.0, h);
            rect(&p.accent, 6.0, 10.0, 14.0, 4.0);
            for (i, len) in [18.0, 12.0, 16.0].iter().enumerate() {
                rect(&p.muted, 6.0, 20.0 + i as f64 * 9.0, *len, 3.0);
            }
            let code = [(&p.magenta, 0.0, 16.0), (&p.fg, 18.0, 22.0), (&p.blue, 0.0, 24.0), (&p.green, 27.0, 18.0), (&p.fg, 0.0, 36.0), (&p.muted, 0.0, 28.0), (&p.red, 0.0, 14.0), (&p.yellow, 17.0, 20.0)];
            for (i, (c, x, len)) in code.iter().enumerate() {
                let line = [0, 0, 1, 1, 2, 3, 4, 4][i];
                rect(c, 38.0 + x, 12.0 + line as f64 * 10.0, *len, 3.5);
            }
        };
        match &palette {
            Some(p) => paint(p),
            // "System": half light, half dark.
            None => {
                for (id, x) in [(crate::themes::LIGHT, 0.0), (crate::themes::DARK, w / 2.0)] {
                    if let Some(p) = crate::themes::find(id).and_then(|t| crate::theme::parse_palette(t.colors)) {
                        cr.save().ok();
                        cr.rectangle(x, 0.0, w / 2.0, h);
                        cr.clip();
                        paint(&p);
                        cr.restore().ok();
                    }
                }
            }
        }
        cr.set_operator(cairo::Operator::Over);
    });
    da
}

fn theme_group(on_change: &OnChange) -> adw::PreferencesGroup {
    let flow = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(true).min_children_per_line(2).max_children_per_line(4).column_spacing(10).row_spacing(12).css_classes(["theme-grid"]).build();
    let current = crate::theme::current_id();
    let mut first: Option<gtk::ToggleButton> = None;
    for (id, name, palette) in crate::theme::choices() {
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
        col.append(&preview(palette));
        col.append(&gtk::Label::builder().label(name).css_classes(["caption"]).build());
        let b = gtk::ToggleButton::builder().child(&col).active(id == current).css_classes(["flat", "theme-choice"]).build();
        match &first {
            Some(f) => b.set_group(Some(f)),
            None => first = Some(b.clone()),
        }
        let cb = on_change.clone();
        b.connect_toggled(move |b| {
            if b.is_active() {
                config::update(|c| c.theme = id.clone());
                cb(Change::Theme);
            }
        });
        flow.insert(&b, -1);
    }
    let g = adw::PreferencesGroup::builder().title(tr("Theme")).build();
    if crate::theme::has_omarchy() {
        g.set_description(Some(tr("“Omarchy” follows your system theme and changes as soon as you change it")));
    }
    g.add(&flow);
    g
}

/// Which LaTeX is in use and, if it is the one rutex installed, what to do with it.
fn latex_group(dialog: &adw::PreferencesDialog) -> adw::PreferencesGroup {
    let row = adw::ActionRow::builder().title("LaTeX").build();
    let button = |label: &str, tooltip: &str, run: fn()| {
        let b = gtk::Button::builder().label(label).tooltip_text(tooltip).valign(gtk::Align::Center).build();
        let dialog = dialog.downgrade();
        b.connect_clicked(move |_| {
            run();
            // The bar of the window shows how it goes.
            if let Some(d) = dialog.upgrade() {
                d.close();
            }
        });
        b
    };
    if latex::working() {
        row.set_subtitle(tr("Installing LaTeX"));
    } else if tex::is_own() {
        row.set_subtitle(&trf("{}, installed by rutex", &[&tex::version().unwrap_or_default()]));
        row.add_suffix(&button(tr("Update"), tr("Download the latest version"), latex::start));
        row.add_suffix(&button(tr("Remove"), tr("Delete the LaTeX that rutex installed"), latex::remove));
    } else if let Some(p) = gtk::glib::find_program_in_path("latexmk").filter(|_| tex::available()) {
        row.set_subtitle(&trf("The one in your system, in {}", &[&p.parent().unwrap_or(&p).display()]));
    } else {
        row.set_subtitle(tr("LaTeX is not installed"));
        row.add_suffix(&button(tr("Install"), tr("Download the latest version"), latex::start));
    }
    group("", &[row.upcast_ref()])
}

pub fn show(parent: &impl IsA<gtk::Widget>, on_change: impl Fn(Change) + 'static) {
    let cfg = config::get();
    let on_change: OnChange = Rc::new(on_change);
    let send = |f: fn(bool) -> Change, set: fn(&mut config::Config, bool)| {
        let cb = on_change.clone();
        move |on: bool| {
            config::update(|c| set(c, on));
            cb(f(on));
        }
    };

    // --- Appearance ---
    // The names stay untranslated, so anyone can find their language.
    let language = adw::ComboRow::builder().title("Language · Idioma").model(&gtk::StringList::new(&["English", "Español"])).selected(if cfg.spanish { 1 } else { 0 }).build();
    let cb = on_change.clone();
    language.connect_selected_notify(move |row| {
        let spanish = row.selected() == 1;
        config::update(|c| c.spanish = spanish);
        cb(Change::Language);
    });
    let pdf_dark = switch(tr("Dark PDF"), tr("Paints pages with the theme colors (on screen only)"), cfg.pdf_dark, send(|_| Change::PdfDark, |c, on| c.pdf_dark = on));
    let toolbar = switch(tr("Formatting toolbar"), tr("Bold, lists, formulas, citations… above the text"), cfg.toolbar, send(|_| Change::Toolbar, |c, on| c.toolbar = on));
    let appearance = page(tr("Appearance"), "rx-palette-symbolic", &[
        &theme_group(&on_change),
        &group(tr("Window"), &[toolbar.upcast_ref(), pdf_dark.upcast_ref()]),
    ]);

    let general = page(tr("General"), "rx-settings-symbolic", &[&group("", &[language.upcast_ref()]), &update::preferences()]);

    // --- Editor ---
    let font = adw::SpinRow::builder().title(tr("Editor font size")).adjustment(&gtk::Adjustment::new(cfg.font_size as f64, 7.0, 32.0, 1.0, 2.0, 0.0)).build();
    let cb = on_change.clone();
    font.connect_value_notify(move |row| {
        let pt = row.value() as u32;
        config::update(|c| c.font_size = pt);
        cb(Change::Font);
    });
    let mut families: Vec<String> = parent.pango_context().list_families().iter().filter(|f| f.is_monospace()).map(|f| f.name().to_string()).filter(|n| n != "Monospace").collect();
    families.sort_by_key(|n| n.to_lowercase());
    families.dedup();
    families.insert(0, tr("The system's").to_string());
    let family = adw::ComboRow::builder()
        .title(tr("Editor font"))
        .model(&gtk::StringList::new(&families.iter().map(String::as_str).collect::<Vec<_>>()))
        .selected(families.iter().skip(1).position(|n| *n == cfg.font).map_or(0, |i| i as u32 + 1))
        .build();
    let cb = on_change.clone();
    family.connect_selected_notify(move |row| {
        let name = if row.selected() == 0 { String::new() } else { families.get(row.selected() as usize).cloned().unwrap_or_default() };
        config::update(|c| c.font = name);
        cb(Change::Font);
    });
    let wrap = switch(tr("Wrap long lines"), "", cfg.wrap, send(Change::Wrap, |c, on| c.wrap = on));
    let autopairs = switch(tr("Auto-close brackets"), tr("{ [ ( $ and \\end{…} when pressing Enter after \\begin{…}"), cfg.autopairs, send(Change::Autopairs, |c, on| c.autopairs = on));
    let vim = switch(tr("Vim mode"), tr("Modal editing, with :w to save and compile"), cfg.vim, send(Change::Vim, |c, on| c.vim = on));
    let spell = switch(tr("Check spelling"), tr("Hover or right-click a word for suggestions"), cfg.spellcheck, send(|_| Change::Spelling, |c, on| c.spellcheck = on));
    let codes = ["auto", "en_US", "en_GB", "es_ES"];
    let spell_lang = adw::ComboRow::builder()
        .title(tr("Spelling language"))
        .model(&gtk::StringList::new(&[tr("Same as the document"), "English (US)", "English (UK)", "Español"]))
        .selected(codes.iter().position(|c| *c == cfg.spell_lang).unwrap_or(0) as u32)
        .build();
    spell.bind_property("active", &spell_lang, "sensitive").sync_create().build();
    let cb = on_change.clone();
    spell_lang.connect_selected_notify(move |row| {
        let code = codes[row.selected() as usize % codes.len()];
        config::update(|c| c.spell_lang = code.to_string());
        cb(Change::Spelling);
    });
    let editor = page(tr("Editor"), "rx-edit-symbolic", &[
        &group(tr("Text"), &[family.upcast_ref(), font.upcast_ref(), wrap.upcast_ref(), autopairs.upcast_ref(), vim.upcast_ref()]),
        &group(tr("Spelling"), &[spell.upcast_ref(), spell_lang.upcast_ref()]),
    ]);

    // --- Build ---
    let autocompile = switch(
        tr("Compile while I write"),
        tr("When off, files are still saved but only compile with Ctrl+S or Ctrl+Enter"),
        cfg.autocompile,
        send(|_| Change::Autocompile, |c, on| c.autocompile = on),
    );
    let delay = adw::SpinRow::builder()
        .title(tr("Wait after the last key"))
        .subtitle(tr("In milliseconds"))
        .adjustment(&gtk::Adjustment::new(cfg.compile_delay_ms as f64, 200.0, 10_000.0, 100.0, 500.0, 0.0))
        .build();
    autocompile.bind_property("active", &delay, "sensitive").sync_create().build();
    let cb = on_change.clone();
    delay.connect_value_notify(move |row| {
        let ms = row.value() as u32;
        config::update(|c| c.compile_delay_ms = ms);
        cb(Change::Autocompile);
    });
    let dialog = adw::PreferencesDialog::builder().title(tr("Preferences")).content_width(640).content_height(620).build();
    let build = page(tr("Build"), "rx-play-symbolic", &[&group(tr("Automatic build"), &[autocompile.upcast_ref(), delay.upcast_ref()]), &latex_group(&dialog)]);
    for p in [&general, &appearance, &editor, &build] {
        dialog.add(p);
    }
    dialog.present(Some(parent));
}

pub fn shortcuts(parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::ShortcutsDialog::new();
    for g in Group::ALL {
        let section = adw::ShortcutsSection::new(Some(tr(g.title())));
        let mut any = false;
        for c in commands::ALL.iter().filter(|c| c.group == g && !c.keys.is_empty()) {
            section.add(adw::ShortcutsItem::new(tr(c.label).trim_end_matches('…'), &crate::platform::accel(c.keys[0])));
            any = true;
        }
        if any {
            dialog.add(section);
        }
    }
    dialog.present(Some(parent));
}

pub fn about(parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::AboutDialog::builder()
        .application_name("rutex")
        .application_icon("dev.fran.Rutex")
        .version(env!("CARGO_PKG_VERSION"))
        .developer_name("Francisco Sandoval")
        .comments(tr("LaTeX editor with live compilation"))
        .website("https://github.com/fransandooo/rutex")
        .issue_url("https://github.com/fransandooo/rutex/issues")
        .license_type(gtk::License::Gpl30)
        .build();
    dialog.add_legal_section("Phosphor Icons", Some("© 2023 Phosphor Icons"), gtk::License::MitX11, None);
    dialog.present(Some(parent));
}
