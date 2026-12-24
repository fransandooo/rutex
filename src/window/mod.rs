//! Ventanas: pantalla de bienvenida y una ventana por proyecto.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::compiler::{self, Outcome};
use crate::config::{self, ThemeMode};
use crate::demo;
use crate::editor::Editor;
use crate::filetree::FileTree;
use crate::history::History;
use crate::completion::{Data, SharedData};
use crate::index::{self, Section};
use crate::logparse::Severity;
use crate::newproject;
use crate::pdf::PdfView;
use crate::prefs::{self, Change};
use crate::quickopen;
use crate::project::Project;
use crate::synctex;
use crate::i18n::{tr, trf};

mod build;
mod cite;
mod files;
mod search;
mod share;
mod welcome;

use welcome::show_welcome;

thread_local! {
    static PROJECTS: RefCell<Vec<Rc<ProjectWindow>>> = const { RefCell::new(Vec::new()) };
    static WELCOME: RefCell<Option<glib::WeakRef<adw::ApplicationWindow>>> = const { RefCell::new(None) };
}

pub fn set_accels(app: &adw::Application) {
    let accels: &[(&str, &[&str])] = &[
        ("win.compile", &["<Ctrl>Return"]),
        ("win.save", &["<Ctrl>s"]),
        ("win.open", &["<Ctrl>o"]),
        ("win.new-file", &["<Ctrl>n"]),
        ("win.find", &["<Ctrl>f"]),
        ("win.forward-sync", &["<Ctrl>j"]),
        ("win.goto-line", &["<Ctrl>g"]),
        ("win.quick-open", &["<Ctrl>p"]),
        ("win.history", &["<Ctrl><Shift>h"]),
        ("win.check", &["<Ctrl><Shift>r"]),
        ("win.symbols", &["<Ctrl><Shift>m"]),
        ("win.fold", &["<Alt>minus", "<Alt>KP_Subtract"]),
        ("win.unfold", &["<Alt>plus", "<Alt>equal", "<Alt>KP_Add"]),
        ("win.fold-all", &["<Ctrl><Alt>minus"]),
        ("win.unfold-all", &["<Ctrl><Alt>plus", "<Ctrl><Alt>equal"]),
        ("win.save-version", &["<Ctrl><Shift>s"]),
        ("win.zoom-in", &["<Ctrl>plus", "<Ctrl>equal", "<Ctrl>KP_Add"]),
        ("win.zoom-out", &["<Ctrl>minus", "<Ctrl>KP_Subtract"]),
        ("win.zoom-fit", &["<Ctrl>0"]),
        ("win.toggle-sidebar", &["F9"]),
        ("win.pdf-fullscreen", &["F11"]),
        ("win.toggle-issues", &["<Ctrl>e"]),
        ("win.show-files", &["<Ctrl><Shift>e"]),
        ("win.show-outline", &["<Ctrl><Shift>o"]),
        ("win.find-in-project", &["<Ctrl><Shift>f"]),
        ("win.close-tab", &["<Ctrl>w"]),
        ("window.close", &["<Ctrl><Shift>w"]),
        ("app.quit", &["<Ctrl>q"]),
        ("app.preferences", &["<Ctrl>comma"]),
        ("app.new-project", &["<Ctrl><Shift>n"]),
        ("app.new-window", &["<Ctrl><Alt>n"]),
        ("app.shortcuts", &["<Ctrl>question", "<Ctrl><Shift>question"]),
    ];
    for (action, keys) in accels {
        app.set_accels_for_action(action, keys);
    }
}

pub fn setup_app_actions(app: &adw::Application) {
    let new_window = gio::SimpleAction::new("new-window", None);
    let weak = app.downgrade();
    new_window.connect_activate(move |_, _| {
        if let Some(app) = weak.upgrade() {
            show_welcome(&app);
        }
    });
    app.add_action(&new_window);

    let quit = gio::SimpleAction::new("quit", None);
    let weak = app.downgrade();
    quit.connect_activate(move |_, _| {
        if let Some(app) = weak.upgrade() {
            for w in app.windows() {
                w.close();
            }
        }
    });
    app.add_action(&quit);

    let vim = gio::SimpleAction::new_stateful("vim", None, &config::get().vim.to_variant());
    vim.connect_activate(|action, _| {
        let enabled = !action.state().and_then(|s| s.get::<bool>()).unwrap_or(false);
        action.set_state(&enabled.to_variant());
        config::update(|c| c.vim = enabled);
        for_each_project(|pw| pw.editor.set_vim(enabled));
    });
    app.add_action(&vim);

    let theme = gio::SimpleAction::new_stateful("theme", Some(glib::VariantTy::STRING), &config::get().theme.id().to_variant());
    theme.connect_activate(|action, param| {
        let Some(id) = param.and_then(|p| p.get::<String>()) else { return };
        let Some(mode) = ThemeMode::ALL.into_iter().find(|m| m.id() == id) else { return };
        action.set_state(&id.to_variant());
        config::update(|c| c.theme = mode);
        crate::theme::apply();
    });
    app.add_action(&theme);

    crate::theme::connect_changed(|| {
        for_each_project(|pw| {
            pw.editor.refresh_scheme();
            pw.pdf.refresh_colors();
        })
    });

    let preferences = gio::SimpleAction::new("preferences", None);
    let weak = app.downgrade();
    preferences.connect_activate(move |_, _| {
        let Some(app) = weak.upgrade() else { return };
        let Some(win) = app.active_window() else { return };
        let app2 = app.clone();
        prefs::show(&win, move |change| apply_change(&app2, change));
    });
    app.add_action(&preferences);

    let spellcheck = gio::SimpleAction::new_stateful("spellcheck", None, &config::get().spellcheck.to_variant());
    let weak = app.downgrade();
    spellcheck.connect_activate(move |action, _| {
        let on = !action.state().and_then(|s| s.get::<bool>()).unwrap_or(true);
        config::update(|c| c.spellcheck = on);
        if let Some(app) = weak.upgrade() {
            apply_change(&app, Change::Spelling);
        }
    });
    app.add_action(&spellcheck);

    let spell_lang = gio::SimpleAction::new_stateful("spell-lang", Some(glib::VariantTy::STRING), &config::get().spell_lang.to_variant());
    let weak = app.downgrade();
    spell_lang.connect_activate(move |_, param| {
        let Some(code) = param.and_then(|p| p.get::<String>()) else { return };
        config::update(|c| c.spell_lang = code);
        if let Some(app) = weak.upgrade() {
            apply_change(&app, Change::Spelling);
        }
    });
    app.add_action(&spell_lang);

    let new_project = gio::SimpleAction::new("new-project", None);
    let weak = app.downgrade();
    new_project.connect_activate(move |_, _| {
        let Some(app) = weak.upgrade() else { return };
        let Some(win) = app.active_window() else { return };
        let a = app.clone();
        newproject::show(&win, move |root| open_project(&a, &root, false));
    });
    app.add_action(&new_project);

    let open_demo = gio::SimpleAction::new("open-demo", None);
    let weak = app.downgrade();
    open_demo.connect_activate(move |_, _| {
        let Some(app) = weak.upgrade() else { return };
        match demo::install() {
            Ok(root) => open_project(&app, &root, false),
            Err(e) => report_error(&app, &trf("Could not prepare the demo: {}", &[&e])),
        }
    });
    app.add_action(&open_demo);

    let shortcuts = gio::SimpleAction::new("shortcuts", None);
    let weak = app.downgrade();
    shortcuts.connect_activate(move |_, _| {
        if let Some(win) = weak.upgrade().and_then(|a| a.active_window()) {
            prefs::shortcuts(&win);
        }
    });
    app.add_action(&shortcuts);
}

/// Aplica en caliente un cambio de las preferencias a todas las ventanas.
fn apply_change(app: &adw::Application, change: Change) {
    match change {
        Change::Language => {
            crate::i18n::set_spanish(config::get().spanish);
            // Fuera del manejador del diálogo, que se destruye con su ventana.
            let app = app.clone();
            glib::idle_add_local_once(move || rebuild_windows(&app));
        }
        Change::Theme => {
            if let Some(action) = app.lookup_action("theme").and_downcast::<gio::SimpleAction>() {
                action.set_state(&config::get().theme.id().to_variant());
            }
            crate::theme::apply();
        }
        Change::FontSize(pt) => crate::theme::set_font_size(pt),
        Change::Wrap(on) => for_each_project(|pw| pw.editor.set_wrap(on)),
        Change::Autopairs(on) => for_each_project(|pw| pw.editor.set_autopairs(on)),
        Change::Vim(on) => {
            if let Some(action) = app.lookup_action("vim").and_downcast::<gio::SimpleAction>() {
                action.set_state(&on.to_variant());
            }
            for_each_project(|pw| pw.editor.set_vim(on));
        }
        Change::PdfDark => for_each_project(|pw| {
            pw.pdf.set_dark_button(config::get().pdf_dark);
            pw.pdf.refresh_colors();
        }),
        Change::Autocompile => {}
        Change::Spelling => for_each_project(|pw| {
            let cfg = config::get();
            for (name, value) in [("spellcheck", cfg.spellcheck.to_variant()), ("spell-lang", cfg.spell_lang.to_variant())] {
                if let Some(a) = app.lookup_action(name).and_downcast::<gio::SimpleAction>() {
                    a.set_state(&value);
                }
            }
            pw.editor.set_spellcheck(config::get().spellcheck);
            pw.update_spell_language();
        }),
    }
}

/// Vuelve a crear todas las ventanas (p. ej. al cambiar de idioma) con los
/// mismos proyectos abiertos. Todo se guarda al cerrar.
fn rebuild_windows(app: &adw::Application) {
    let _hold = app.hold(); // que la app no se cierre al quedarse sin ventanas
    let roots: Vec<PathBuf> = PROJECTS.with(|p| p.borrow().iter().map(|pw| pw.project.borrow().root.clone()).collect());
    let projects = PROJECTS.with(|p| p.borrow().clone());
    for pw in projects {
        pw.window.close();
    }
    if let Some(w) = WELCOME.with(|w| w.borrow_mut().take()).and_then(|w| w.upgrade()) {
        w.close();
    }
    if roots.is_empty() {
        show_welcome(app);
    }
    for root in roots {
        open_project(app, &root, false);
    }
}

fn for_each_project(f: impl Fn(&Rc<ProjectWindow>)) {
    let projects = PROJECTS.with(|p| p.borrow().clone());
    for pw in &projects {
        f(pw);
    }
}

pub fn save_all_projects() {
    for_each_project(|pw| {
        pw.editor.save_all();
    });
}

/// Launching rutex again (from the app launcher, say) opens another window
/// in the same process, where another project can be opened: cheaper than a
/// second process, which would load GTK, the theme and the dictionaries again.
pub fn activate(app: &adw::Application) {
    show_welcome(app);
}

/// Abre un proyecto (carpeta o archivo .tex). Si ya está abierto, lo enfoca.
pub fn open_project(app: &adw::Application, path: &Path, create: bool) {
    let Ok(canon) = fs::canonicalize(path) else {
        report_error(app, &trf("Does not exist: {}", &[&path.display()]));
        return;
    };
    let existing = PROJECTS.with(|p| p.borrow().iter().find(|pw| canon.starts_with(&pw.project.borrow().root)).cloned());
    if let Some(pw) = existing {
        if canon.is_file() {
            let rel = canon.strip_prefix(&pw.project.borrow().root).unwrap().to_path_buf();
            pw.open_file(&rel);
        }
        pw.window.present();
        return;
    }

    let guess_root = if canon.is_dir() { canon.clone() } else { canon.parent().unwrap().to_path_buf() };
    match Project::open(&canon, config::get().main_for(&guess_root), create) {
        Ok((project, first)) => {
            config::update(|c| c.add_recent(project.root.clone()));
            let pw = ProjectWindow::new(app, project, &first);
            PROJECTS.with(|p| p.borrow_mut().push(pw.clone()));
            pw.window.present();
            if let Some(w) = WELCOME.with(|w| w.borrow_mut().take()).and_then(|w| w.upgrade()) {
                w.close();
            }
        }
        Err(e) => report_error(app, &trf("Could not open {}:\n{}", &[&canon.display(), &e])),
    }
}

fn report_error(app: &adw::Application, msg: &str) {
    let dialog = adw::AlertDialog::new(Some("rutex"), Some(msg));
    dialog.add_response("ok", tr("OK"));
    match app.active_window() {
        Some(w) => dialog.present(Some(&w)),
        None => {
            show_welcome(app);
            dialog.present(app.active_window().as_ref());
        }
    }
}

fn pick_folder(app: &adw::Application, parent: Option<&gtk::Window>, create: bool) {
    let title = if create { tr("New project folder") } else { tr("Open project") };
    let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
    let app = app.clone();
    dialog.select_folder(parent, gio::Cancellable::NONE, move |res| {
        if let Some(path) = res.ok().and_then(|f| f.path()) {
            open_project(&app, &path, create);
        }
    });
}

fn theme_menu() -> gio::Menu {
    let themes = gio::Menu::new();
    for mode in ThemeMode::ALL {
        let item = gio::MenuItem::new(Some(mode.label()), None);
        item.set_action_and_target_value(Some("app.theme"), Some(&mode.id().to_variant()));
        themes.append_item(&item);
    }
    themes
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Busy,
    Ok,
    Warning,
    Error,
}

/// 12345 → "12.345".
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(crate::i18n::thousands_sep());
        }
        out.push(c);
    }
    out
}

/// `/home/u/tfm` → `~/tfm`.
fn tilde(path: &Path) -> String {
    let home = glib::home_dir();
    match path.strip_prefix(&home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Widgets of the "Search" sidebar page.
struct SearchUi {
    entry: gtk::SearchEntry,
    case: gtk::ToggleButton,
    word: gtk::ToggleButton,
    replace: gtk::Entry,
    replace_btn: gtk::Button,
    summary: gtk::Label,
    results: gtk::ListBox,
}

#[derive(Default)]
struct CompileState {
    running: bool,
    pending: bool,
    pid: Option<i32>,
}

/// Problema ya resuelto a una ruta del proyecto.
struct ShownIssue {
    severity: Severity,
    file: Option<PathBuf>,
    line: Option<u32>,
    message: String,
}

pub struct ProjectWindow {
    pub window: adw::ApplicationWindow,
    app: adw::Application,
    project: RefCell<Project>,
    editor: Rc<Editor>,
    pdf: Rc<PdfView>,
    toasts: adw::ToastOverlay,
    tree: Rc<FileTree>,
    spinner: adw::Spinner,
    status_icon: gtk::Image,
    status: gtk::Label,
    issues_btn: gtk::ToggleButton,
    sync_btn: gtk::Button,
    engine_label: gtk::Label,
    words_label: gtk::Label,
    words_popover: gtk::Popover,
    word_count: RefCell<Option<compiler::WordCount>>,
    spell_label: gtk::Label,
    title_label: gtk::Label,
    issues_revealer: gtk::Revealer,
    issues_list: gtk::ListBox,
    issues_stack: gtk::Stack,
    output: gtk::TextView,
    issues: RefCell<Vec<ShownIssue>>,
    badboxes: RefCell<Vec<ShownIssue>>,
    missing_banner: adw::Banner,
    install_command: RefCell<String>,
    compile: RefCell<CompileState>,
    autosave: RefCell<Option<glib::SourceId>>,
    pdf_mtime: Cell<Option<SystemTime>>,
    data: SharedData,
    index_generation: Cell<u64>,
    outline_list: gtk::ListBox,
    search: SearchUi,
    search_hits: RefCell<Vec<Option<crate::search::Hit>>>,
    search_generation: Cell<u64>,
    sections: adw::ToggleGroup,
    split: adw::OverlaySplitView,
    toolbar: adw::ToolbarView,
    editor_col: gtk::Box,
    /// Modo «PDF en grande»: guarda si la barra lateral estaba visible.
    pdf_full: Cell<Option<bool>>,
    /// Local version history (None if git is not installed).
    history: Option<Arc<History>>,
    math: Rc<crate::mathpreview::MathPreview>,
    /// History version the margin change bars compare against.
    baseline: RefCell<Option<String>>,
}

impl ProjectWindow {
    fn new(app: &adw::Application, project: Project, first: &Path) -> Rc<ProjectWindow> {
        let data = SharedData::default();
        let editor = Editor::new(project.root.clone(), data.clone());
        let pdf = PdfView::new();

        // --- Barra superior ---
        // «Centro de mando»: proyecto y archivo actual; al pulsarlo, apertura rápida.
        let title_label = gtk::Label::builder().label(project.name()).ellipsize(gtk::pango::EllipsizeMode::Middle).hexpand(true).build();
        let title_box = gtk::Box::builder().spacing(8).build();
        title_box.append(&gtk::Image::from_icon_name("system-search-symbolic"));
        title_box.append(&title_label);
        title_box.append(&gtk::Label::builder().label("Ctrl P").css_classes(["kbd"]).build());
        let title = gtk::Button::builder()
            .child(&title_box)
            .action_name("win.quick-open")
            .tooltip_text(tilde(&project.root))
            .css_classes(["command-center"])
            .build();
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&title));

        let sidebar_btn = gtk::ToggleButton::builder().icon_name("sidebar-show-symbolic").active(true).tooltip_text(tr("Sidebar (F9)")).build();
        header.pack_start(&sidebar_btn);

        // Every feature is reachable from here; GTK shows each shortcut next to it.
        let menu = gio::Menu::new();
        let section = |title: &str, items: &[(&str, &str)]| {
            let s = gio::Menu::new();
            for (label, action) in items {
                s.append(Some(label), Some(action));
            }
            menu.append_section(Some(title), &s);
        };
        section(tr("Project"), &[
            (tr("New file…"), "win.new-file"),
            (tr("New window"), "app.new-window"),
            (tr("New project…"), "app.new-project"),
            (tr("Open project…"), "win.open"),
            (tr("Open the demo"), "app.open-demo"),
            (tr("Use this file as main"), "win.set-main"),
        ]);
        section(tr("Tools"), &[
            (tr("Find in project"), "win.find-in-project"),
            (tr("Quick open"), "win.quick-open"),
            (tr("Check before submitting…"), "win.check"),
            (tr("Version history…"), "win.history"),
            (tr("Sync with Git"), "win.sync"),
            (tr("Save a version…"), "win.save-version"),
        ]);
        section(tr("PDF"), &[
            (tr("Fullscreen PDF"), "win.pdf-fullscreen"),
            (tr("Save PDF to the project folder"), "win.export-pdf"),
            (tr("Export to Word (.docx)…"), "win.export-docx"),
            (tr("Open PDF in external viewer"), "win.open-pdf"),
            (tr("Clean auxiliary files"), "win.clean"),
        ]);
        let view = gio::Menu::new();
        view.append_submenu(Some(tr("Theme")), &theme_menu());
        view.append(Some(tr("Fold section")), Some("win.fold"));
        view.append(Some(tr("Unfold section")), Some("win.unfold"));
        view.append(Some(tr("Fold all sections")), Some("win.fold-all"));
        view.append(Some(tr("Unfold everything")), Some("win.unfold-all"));
        view.append(Some(tr("Check spelling")), Some("app.spellcheck"));
        view.append(Some(tr("Vim mode")), Some("app.vim"));
        menu.append_section(Some(tr("View")), &view);
        let s4 = gio::Menu::new();
        s4.append(Some(tr("Preferences")), Some("app.preferences"));
        s4.append(Some(tr("Keyboard shortcuts")), Some("app.shortcuts"));
        menu.append_section(None, &s4);
        let menu_btn = gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu).primary(true).tooltip_text(tr("Menu")).build();

        let compile_btn = gtk::Button::builder()
            .icon_name("media-playback-start-symbolic")
            .tooltip_text(tr("Compile (Ctrl+Enter)"))
            .action_name("win.compile")
            .css_classes(["compile-button"])
            .build();

        // Estado de la compilación: también abre el panel de problemas.
        let spinner = adw::Spinner::builder().visible(false).build();
        let status_icon = gtk::Image::from_icon_name("emblem-ok-symbolic");
        let status = gtk::Label::new(Some(tr("Ready")));
        let status_box = gtk::Box::builder().spacing(6).build();
        status_box.append(&spinner);
        status_box.append(&status_icon);
        status_box.append(&status);
        let issues_btn = gtk::ToggleButton::builder().child(&status_box).tooltip_text(tr("Problems and output (Ctrl+E)")).css_classes(["flat", "compile-status"]).build();

        let history_btn = gtk::Button::builder().icon_name("document-open-recent-symbolic").tooltip_text(tr("Version history (Ctrl+Shift+H)")).action_name("win.history").build();
        // Only shown for projects in a Git repository with a remote.
        let sync_btn = gtk::Button::builder().icon_name("emblem-synchronizing-symbolic").tooltip_text(tr("Sync with Git")).action_name("win.sync").visible(false).build();
        header.pack_end(&menu_btn);
        // Its own button: images, tables, symbols and references are easy to find.
        let insert_btn = gtk::MenuButton::builder()
            .child(&adw::ButtonContent::builder().icon_name("list-add-symbolic").label(tr("Insert")).build())
            .menu_model(&crate::insert::menu())
            .tooltip_text(tr("Insert an image, a table, a symbol or a reference"))
            .css_classes(["flat"])
            .build();
        header.pack_start(&insert_btn);
        header.pack_end(&history_btn);
        header.pack_end(&sync_btn);
        header.pack_end(&compile_btn);
        header.pack_end(&issues_btn);

        // --- Barra lateral ---
        let tree = FileTree::new(project.root.clone(), project.main.clone());
        let sections = adw::ToggleGroup::builder().css_classes(["round", "sidebar-switcher"]).homogeneous(true).hexpand(true).build();
        sections.add(adw::Toggle::builder().name("files").label(tr("Files")).build());
        sections.add(adw::Toggle::builder().name("outline").label(tr("Outline")).build());
        sections.add(adw::Toggle::builder().name("search").label(tr("Search")).build());
        sections.set_active_name(Some("files"));
        let new_file_btn = gtk::Button::builder().icon_name("document-new-symbolic").tooltip_text(tr("New file (Ctrl+N)")).action_name("win.new-file").css_classes(["flat"]).build();
        let new_folder_btn = gtk::Button::builder()
            .icon_name("folder-new-symbolic")
            .tooltip_text(tr("New folder"))
            .action_name("win.tree-new-folder")
            .action_target(&"".to_variant())
            .css_classes(["flat"])
            .build();
        let sidebar_header = gtk::Box::builder().spacing(2).css_classes(["sidebar-header"]).build();
        sidebar_header.append(&sections);

        let files_title = gtk::Label::builder().label(project.name().to_uppercase()).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["sidebar-title"]).build();
        let files_header = gtk::Box::builder().spacing(2).css_classes(["pane-header"]).build();
        files_header.append(&files_title);
        files_header.append(&new_file_btn);
        files_header.append(&new_folder_btn);
        let files_pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
        files_pane.append(&files_header);
        files_pane.append(&tree.widget);

        let outline_list = gtk::ListBox::builder().css_classes(["navigation-sidebar", "outline"]).build();
        outline_list.set_placeholder(Some(
            &gtk::Label::builder().label(tr("No sections yet.\nUse \\section{…}")).justify(gtk::Justification::Center).css_classes(["dim-label"]).margin_top(24).build(),
        ));
        let outline_scroller = gtk::ScrolledWindow::builder().child(&outline_list).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();

        let sidebar_stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vexpand(true).build();
        sidebar_stack.add_named(&files_pane, Some("files"));
        sidebar_stack.add_named(&outline_scroller, Some("outline"));

        // --- Search in the project ---
        let search_entry = gtk::SearchEntry::builder().placeholder_text(tr("Search in project…")).hexpand(true).build();
        let case_btn = gtk::ToggleButton::builder().label("Aa").tooltip_text(tr("Match case")).css_classes(["flat"]).build();
        let word_btn = gtk::ToggleButton::builder().label("W").tooltip_text(tr("Whole word")).css_classes(["flat"]).build();
        let search_row = gtk::Box::builder().spacing(2).build();
        search_row.append(&search_entry);
        search_row.append(&case_btn);
        search_row.append(&word_btn);
        let replace_entry = gtk::Entry::builder().placeholder_text(tr("Replace with…")).hexpand(true).build();
        let replace_btn = gtk::Button::builder().icon_name("edit-find-replace-symbolic").tooltip_text(tr("Replace all (a version is saved first)")).css_classes(["flat"]).sensitive(false).build();
        let replace_row = gtk::Box::builder().spacing(2).build();
        replace_row.append(&replace_entry);
        replace_row.append(&replace_btn);
        let search_summary = gtk::Label::builder().xalign(0.0).css_classes(["dim-label", "caption"]).build();
        let search_results = gtk::ListBox::builder().css_classes(["navigation-sidebar", "search-results"]).build();
        let search_controls = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).margin_start(10).margin_end(10).margin_top(4).margin_bottom(4).build();
        search_controls.append(&search_row);
        search_controls.append(&replace_row);
        search_controls.append(&search_summary);
        let search_pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
        search_pane.append(&search_controls);
        search_pane.append(&gtk::ScrolledWindow::builder().child(&search_results).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build());
        sidebar_stack.add_named(&search_pane, Some("search"));
        sections.bind_property("active-name", &sidebar_stack, "visible-child-name").sync_create().build();

        let sidebar = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["rutex-sidebar"]).build();
        sidebar.append(&sidebar_header);
        sidebar.append(&sidebar_stack);

        // --- Panel de problemas ---
        let issues_list = gtk::ListBox::builder().css_classes(["issues"]).build();
        let output = gtk::TextView::builder().editable(false).monospace(true).wrap_mode(gtk::WrapMode::WordChar).left_margin(10).top_margin(6).build();
        let issues_stack = gtk::Stack::new();
        issues_stack.add_titled(&gtk::ScrolledWindow::builder().child(&issues_list).build(), Some("issues"), tr("Problems"));
        issues_stack.add_titled(&gtk::ScrolledWindow::builder().child(&output).build(), Some("output"), tr("latexmk output"));
        issues_stack.set_vexpand(true);
        let switcher = gtk::StackSwitcher::builder().stack(&issues_stack).halign(gtk::Align::Start).build();
        let close_issues = gtk::Button::builder().icon_name("window-close-symbolic").css_classes(["flat", "circular"]).halign(gtk::Align::End).hexpand(true).action_name("win.toggle-issues").build();
        let panel_header = gtk::Box::builder().css_classes(["panel-header"]).build();
        panel_header.append(&switcher);
        panel_header.append(&close_issues);
        let panel = gtk::Box::builder().orientation(gtk::Orientation::Vertical).height_request(200).css_classes(["issues-panel"]).build();
        panel.append(&panel_header);
        panel.append(&issues_stack);
        // vexpand(false) explícito: si no, el revealer hereda el vexpand de su
        // contenido incluso oculto y le roba medio alto al editor.
        let issues_revealer = gtk::Revealer::builder().child(&panel).transition_type(gtk::RevealerTransitionType::SlideUp).vexpand(false).build();

        // --- Barra de estado ---
        let engine_label = gtk::Label::new(None);
        let words_label = gtk::Label::new(None);
        let words_popover = gtk::Popover::builder().css_classes(["words-popover"]).build();
        let words_btn = gtk::MenuButton::builder().child(&words_label).popover(&words_popover).css_classes(["flat", "words-button"]).tooltip_text(tr("Words per chapter and goal")).build();
        let spell_label = gtk::Label::new(None);
        let spell_box = gtk::Box::builder().spacing(5).build();
        spell_box.append(&gtk::Image::from_icon_name("tools-check-spelling-symbolic"));
        spell_box.append(&spell_label);
        let spell_menu = gio::Menu::new();
        spell_menu.append(Some(tr("Check spelling")), Some("app.spellcheck"));
        let langs = gio::Menu::new();
        for (code, name) in [("auto", tr("Same as the document (babel)")), ("en_US", "English (US)"), ("en_GB", "English (UK)"), ("es_ES", "Español")] {
            let item = gio::MenuItem::new(Some(name), None);
            item.set_action_and_target_value(Some("app.spell-lang"), Some(&code.to_variant()));
            langs.append_item(&item);
        }
        spell_menu.append_section(Some(tr("Spelling language")), &langs);
        let spell_btn = gtk::MenuButton::builder().child(&spell_box).menu_model(&spell_menu).css_classes(["flat", "words-button"]).tooltip_text(tr("Spelling: click to change the language or turn it off")).build();
        let statusbar = gtk::Box::builder().spacing(16).css_classes(["statusbar"]).build();
        statusbar.append(&editor.position_label);
        statusbar.append(&editor.vim_label);
        statusbar.append(&gtk::Box::builder().hexpand(true).build());
        statusbar.append(&spell_btn);
        statusbar.append(&words_btn);
        statusbar.append(&engine_label);

        let editor_col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["editor-column"]).build();
        let missing_banner = adw::Banner::builder().revealed(false).build();
        editor_col.append(&missing_banner);
        editor_col.append(&editor.widget);
        editor_col.append(&issues_revealer);
        editor_col.append(&statusbar);

        let main = gtk::Paned::builder().start_child(&editor_col).end_child(&pdf.widget).shrink_start_child(false).shrink_end_child(false).build();
        // Con Hyprland el tamaño de la ventana lo decide el gestor: repartimos
        // el espacio cuando sabemos cuánto hay…
        // y mantenemos la proporción cuando Hyprland cambia el tamaño de la ventana
        // (si arrastras el separador, se recuerda tu proporción).
        let ratio = Rc::new(Cell::new(0.52));
        let adjusting = Rc::new(Cell::new(false));
        let (r, a) = (ratio.clone(), adjusting.clone());
        // The ratio is over the whole width (max_position excludes the PDF's minimum).
        let total = |paned: &gtk::Paned| {
            let pdf_min = paned.end_child().map_or(0, |c| c.measure(gtk::Orientation::Horizontal, -1).0);
            (paned.max_position() + pdf_min) as f64
        };
        main.connect_max_position_notify(move |paned| {
            if paned.max_position() > 300 {
                a.set(true);
                paned.set_position((total(paned) * r.get()) as i32);
                a.set(false);
            }
        });
        main.connect_position_notify(move |paned| {
            if !adjusting.get() && paned.max_position() > 300 {
                ratio.set((paned.position() as f64 / total(paned)).clamp(0.2, 0.8));
            }
        });

        let split = adw::OverlaySplitView::builder()
            .sidebar(&sidebar)
            .content(&main)
            .min_sidebar_width(230.0)
            .max_sidebar_width(320.0)
            .sidebar_width_fraction(0.16)
            .build();
        sidebar_btn.bind_property("active", &split, "show-sidebar").bidirectional().sync_create().build();

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&split));

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&toasts));
        toolbar.set_top_bar_style(adw::ToolbarStyle::Flat);

        let math = crate::mathpreview::MathPreview::new(project.root.clone(), &project.build_dir);
        editor.set_math_preview(math.clone());
        editor.set_main(&project.main);
        let history = crate::history::git_available().then(|| Arc::new(History::for_project(&project.root, &project.build_dir)));
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title(format!("{} — rutex", project.name()))
            .default_width(1500)
            .default_height(920)
            .content(&toolbar)
            .build();

        let this = Rc::new(ProjectWindow {
            window,
            app: app.clone(),
            project: RefCell::new(project),
            editor,
            pdf,
            toasts,
            tree,
            spinner,
            status_icon,
            status,
            issues_btn,
            sync_btn,
            engine_label,
            words_label,
            words_popover,
            word_count: RefCell::default(),
            spell_label,
            title_label,
            issues_revealer,
            issues_list,
            issues_stack,
            output,
            issues: RefCell::default(),
            badboxes: RefCell::default(),
            missing_banner,
            install_command: RefCell::default(),
            compile: RefCell::default(),
            autosave: RefCell::default(),
            pdf_mtime: Cell::new(None),
            data,
            index_generation: Cell::new(0),
            outline_list,
            search: SearchUi { entry: search_entry, case: case_btn, word: word_btn, replace: replace_entry, replace_btn, summary: search_summary, results: search_results },
            search_hits: RefCell::default(),
            search_generation: Cell::new(0),
            sections,
            split,
            toolbar,
            editor_col,
            pdf_full: Cell::new(None),
            history,
            math,
            baseline: RefCell::default(),
        });

        this.issues_btn.bind_property("active", &this.issues_revealer, "reveal-child").sync_create().build();
        this.editor.set_vim(config::get().vim);
        this.connect_signals();
        this.add_actions(&sidebar_btn);
        this.open_file(first);
        this.editor.focus();

        // PDF de la sesión anterior: vista previa instantánea mientras se recompila.
        let pdf_path = this.project.borrow().pdf_path();
        if let Ok(mtime) = fs::metadata(&pdf_path).and_then(|m| m.modified()) {
            this.pdf_mtime.set(Some(mtime));
            this.pdf.load(pdf_path);
        }
        this.compile();
        this.refresh_index();
        this.refresh_baseline();
        this.refresh_sync_status();
        this
    }

    fn connect_signals(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.editor.connect_change(move || {
            if let Some(this) = weak.upgrade() {
                this.schedule_autosave();
            }
        });
        let weak = Rc::downgrade(self);
        self.pdf.connect_dark_toggled(move |on| {
            if weak.upgrade().is_some() {
                config::update(|c| c.pdf_dark = on);
                for_each_project(|pw| {
                    pw.pdf.set_dark_button(on);
                    pw.pdf.refresh_colors();
                });
            }
        });
        let weak = Rc::downgrade(self);
        self.pdf.connect_fullscreen(move |_| {
            if let Some(this) = weak.upgrade() {
                this.toggle_pdf_fullscreen();
            }
        });
        // Esc sale del modo «PDF en grande» (en captura: el foco puede estar en
        // un widget oculto que se tragaría la tecla).
        let esc = gtk::EventControllerKey::new();
        esc.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        esc.connect_key_pressed(move |_, key, _, _| {
            if let Some(this) = weak.upgrade()
                && key == gtk::gdk::Key::Escape
                && this.pdf_full.get().is_some()
            {
                this.toggle_pdf_fullscreen();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.window.add_controller(esc);

        let weak = Rc::downgrade(self);
        self.missing_banner.connect_button_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                let cmd = this.install_command.borrow().clone();
                this.window.clipboard().set_text(&cmd);
                this.toast(&trf("Copied: {} — paste it in a terminal, then compile again", &[&cmd]));
            }
        });

        let weak = Rc::downgrade(self);
        self.editor.connect_message(move |msg| {
            if let Some(this) = weak.upgrade() {
                this.toast(msg);
            }
        });

        let weak = Rc::downgrade(self);
        self.editor.connect_loaded(move |rel| {
            if let Some(this) = weak.upgrade() {
                this.load_baseline_for(rel);
            }
        });

        let weak = Rc::downgrade(self);
        self.editor.connect_issue_click(move |rel, line| {
            if let Some(this) = weak.upgrade() {
                this.show_issue(rel, line);
            }
        });
        let weak = Rc::downgrade(self);
        self.editor.connect_save(move || {
            if let Some(this) = weak.upgrade() {
                this.save_and_compile();
            }
        });

        let weak = Rc::downgrade(self);
        self.editor.connect_switch(move || {
            if let Some(this) = weak.upgrade() {
                let name = this.project.borrow().name();
                match this.editor.current() {
                    Some(rel) => this.title_label.set_label(&format!("{name}  ·  {}", rel.display())),
                    None => this.title_label.set_label(&name),
                }
                if let Some(rel) = this.editor.current() {
                    this.tree.select(&rel);
                }
            }
        });

        self.connect_search();

        let weak = Rc::downgrade(self);
        self.outline_list.connect_row_activated(move |_, row| {
            let Some(this) = weak.upgrade() else { return };
            let target = this.data.borrow().index.outline.get(row.index() as usize).map(|s| (s.file.clone(), s.line));
            if let Some((file, line)) = target {
                this.goto(&file, line);
            }
        });

        let weak = Rc::downgrade(self);
        self.tree.connect_open(move |rel| {
            if let Some(this) = weak.upgrade() {
                this.open_path(rel);
            }
        });

        let weak = Rc::downgrade(self);
        self.issues_list.connect_row_activated(move |_, row| {
            let Some(this) = weak.upgrade() else { return };
            let target = {
                let issues = this.issues.borrow();
                issues.get(row.index() as usize).map(|i| (i.file.clone(), i.line))
            };
            if let Some((file, line)) = target {
                let file = file.unwrap_or_else(|| this.project.borrow().main.clone());
                this.goto(&file, line.unwrap_or(1));
            }
        });

        let weak = Rc::downgrade(self);
        self.pdf.connect_inverse(move |pos, fallback| {
            let Some(this) = weak.upgrade() else { return };
            let p = this.project.borrow().clone();
            let weak = Rc::downgrade(&this);
            glib::spawn_future_local(async move {
                // SyncTeX apunta a archivos generados (main.toc, main.bbl…) cuando
                // se pulsa el índice o la bibliografía: esos no son del proyecto.
                let lookup = |pos| {
                    let p = p.clone();
                    async move {
                        let (input, line) = synctex::edit(p.root.clone(), p.build_dir.clone(), p.pdf_path(), pos).await?;
                        p.relativize(&input).filter(|rel| p.root.join(rel).is_file()).map(|rel| (rel, line))
                    }
                };
                let mut found = lookup(pos).await;
                if found.is_none() && let Some(target) = fallback {
                    found = lookup(target).await;
                }
                let Some(this) = weak.upgrade() else { return };
                match found {
                    Some((rel, line)) => this.goto(&rel, line),
                    None => this.toast(tr("That part is generated by LaTeX (table of contents, bibliography…) and has no source line")),
                }
            });
        });

        let weak = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |w| {
            if !w.is_active() {
                return;
            }
            let Some(this) = weak.upgrade() else { return };
            this.refresh_files();
            if this.editor.reload_external() {
                this.compile();
            }
            this.refresh_sync_status();
        });

        let weak = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            if let Some(this) = weak.upgrade() {
                this.save();
                if let Some(id) = this.autosave.borrow_mut().take() {
                    id.remove();
                }
                if let Some(pid) = this.compile.borrow_mut().pid.take() {
                    compiler::kill(pid);
                }
                // A last version when closing (only if something changed; quick).
                if let Some(h) = &this.history {
                    let _ = h.snapshot(None);
                }
                PROJECTS.with(|p| p.borrow_mut().retain(|pw| !Rc::ptr_eq(pw, &this)));
            }
            glib::Propagation::Proceed
        });
    }

    fn add_actions(self: &Rc<Self>, sidebar_btn: &gtk::ToggleButton) {
        type Handler = Box<dyn Fn(&Rc<ProjectWindow>)>;
        let add = |name: &str, f: Handler| {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    f(&this);
                }
            });
            self.window.add_action(&action);
        };

        add("compile", Box::new(|t| t.save_and_compile()));
        add("save", Box::new(|t| t.save_and_compile()));
        add("open", Box::new(|t| pick_folder(&t.app, Some(t.window.upcast_ref()), false)));
        add("find", Box::new(|t| t.editor.find()));
        add("forward-sync", Box::new(|t| t.forward_sync()));
        add("goto-line", Box::new(|t| t.goto_line_dialog()));
        add("quick-open", Box::new(|t| t.quick_open()));
        add("history", Box::new(|t| t.show_history()));
        add("check", Box::new(|t| t.show_check()));
        add("insert-image", Box::new(|t| t.pick_and_insert(true)));
        add("insert-csv", Box::new(|t| t.pick_and_insert(false)));
        add("add-reference", Box::new(|t| t.add_reference_dialog()));
        add("symbols", Box::new(|t| {
            if t.editor.current_view().is_none() {
                t.toast(tr("Open a .tex file first"));
                return;
            }
            let weak = Rc::downgrade(t);
            crate::symbols::show(&t.window, move |cmd| {
                if let Some(this) = weak.upgrade() {
                    this.editor.insert_symbol(cmd);
                }
            });
        }));
        add("zotero-cite", Box::new(|t| t.zotero_cite()));
        add("save-version", Box::new(|t| t.save_version()));
        add("zoom-in", Box::new(|t| t.pdf.zoom(1)));
        add("zoom-out", Box::new(|t| t.pdf.zoom(-1)));
        add("zoom-fit", Box::new(|t| t.pdf.zoom(0)));
        add("new-file", Box::new(|t| {
            let dir = t.editor.current().and_then(|c| c.parent().map(Path::to_path_buf)).unwrap_or_default();
            t.new_file_dialog(&dir);
        }));
        add("set-main", Box::new(|t| {
            if let Some(rel) = t.editor.current() {
                t.set_main(&rel);
            }
        }));
        add("export-pdf", Box::new(|t| t.export_pdf()));
        add("export-docx", Box::new(|t| t.export_docx()));
        add("sync", Box::new(|t| t.sync()));
        add("fold", Box::new(|t| t.editor.folds().iter().for_each(|f| f.fold_at_cursor())));
        add("unfold", Box::new(|t| t.editor.folds().iter().for_each(|f| f.unfold_at_cursor())));
        add("fold-all", Box::new(|t| t.editor.folds().iter().for_each(|f| f.fold_all())));
        add("unfold-all", Box::new(|t| t.editor.folds().iter().for_each(|f| f.unfold_all())));
        add("open-pdf", Box::new(|t| t.open_pdf_external()));
        add("clean", Box::new(|t| t.clean()));
        add("show-files", Box::new(|t| t.show_sidebar("files")));
        add("show-outline", Box::new(|t| t.show_sidebar("outline")));
        add("find-in-project", Box::new(|t| t.find_in_project()));
        add("pdf-fullscreen", Box::new(|t| t.toggle_pdf_fullscreen()));
        add("close-tab", Box::new(|t| t.editor.close_current()));
        add("toggle-issues", Box::new(|t| t.issues_btn.set_active(!t.issues_revealer.reveals_child())));
        let btn = sidebar_btn.clone();
        add("toggle-sidebar", Box::new(move |_| btn.set_active(!btn.is_active())));

        // Acciones del árbol de archivos: reciben la ruta relativa como parámetro.
        type PathHandler = Box<dyn Fn(&Rc<ProjectWindow>, PathBuf)>;
        let add_path = |name: &str, f: PathHandler| {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, param| {
                if let (Some(this), Some(rel)) = (weak.upgrade(), param.and_then(|p| p.get::<String>())) {
                    f(&this, PathBuf::from(rel));
                }
            });
            self.window.add_action(&action);
        };
        add_path("tree-new-file", Box::new(|t, dir| t.new_file_dialog(&dir)));
        add_path("tree-new-folder", Box::new(|t, dir| t.new_folder_dialog(&dir)));
        add_path("tree-rename", Box::new(|t, rel| t.rename_dialog(&rel)));
        add_path("tree-trash", Box::new(|t, rel| t.trash_dialog(&rel)));
        add_path("tree-set-main", Box::new(|t, rel| t.set_main(&rel)));
        add_path("tree-copy-path", Box::new(|t, rel| {
            let abs = t.project.borrow().root.join(&rel);
            t.window.clipboard().set_text(&abs.to_string_lossy());
            t.toast(tr("Path copied"));
        }));
        add_path("tree-reveal", Box::new(|t, rel| {
            let abs = t.project.borrow().root.join(&rel);
            let file = gio::File::for_path(&abs);
            let launcher = gtk::FileLauncher::new(Some(&file));
            if abs.is_dir() {
                launcher.launch(Some(&t.window), gio::Cancellable::NONE, |_| {});
            } else {
                launcher.open_containing_folder(Some(&t.window), gio::Cancellable::NONE, |_| {});
            }
        }));
    }

    fn toast(&self, msg: &str) {
        self.toasts.add_toast(adw::Toast::builder().title(glib::markup_escape_text(msg)).timeout(3).build());
    }

    fn open_file(self: &Rc<Self>, rel: &Path) {
        if let Err(e) = self.editor.open(rel) {
            self.toast(&e);
        }
    }

    fn goto(self: &Rc<Self>, rel: &Path, line: u32) {
        if let Err(e) = self.editor.goto(rel, line) {
            self.toast(&e);
        }
    }

    /// Dictionary from the preferences or the document's babel language.
    fn update_spell_language(&self) {
        let cfg = config::get();
        let p = self.project.borrow();
        let main_src = fs::read_to_string(p.root.join(&p.main)).unwrap_or_default();
        self.math.set_main(&main_src);
        let wanted = crate::spell::resolve(&cfg.spell_lang, &main_src);
        let used = self.editor.set_spell_language(&wanted);
        match (cfg.spellcheck, used) {
            (false, _) => self.spell_label.set_label(tr("Spelling off")),
            (true, Some(code)) => self.spell_label.set_label(&crate::spell::display_name(&code)),
            (true, None) => self.spell_label.set_label(&trf("No dictionary for {} (install hunspell-{})", &[&wanted, &wanted.split('_').next().unwrap_or("")])),
        }
    }

    /// Recalcula esquema, etiquetas y bibliografía en un hilo aparte.
    fn refresh_index(self: &Rc<Self>) {
        self.update_spell_language();
        let generation = self.index_generation.get() + 1;
        self.index_generation.set(generation);
        let p = self.project.borrow().clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let built = gio::spawn_blocking(move || {
                let idx = index::build(&p.root, &p.main, &p.files);
                let tex: Vec<PathBuf> = p.files.iter().filter(|f| crate::project::has_ext(f, "tex")).cloned().collect();
                (idx, tex, crate::project::images(&p.root))
            })
            .await;
            let Some(this) = weak.upgrade() else { return };
            if this.index_generation.get() != generation {
                return;
            }
            if let Ok((idx, tex_files, images)) = built {
                this.fill_outline(&idx.outline);
                *this.data.borrow_mut() = Data { index: idx, tex_files, images };
            }
        });
    }

    /// Pantalla completa solo con el PDF (F11 / Esc).
    fn toggle_pdf_fullscreen(&self) {
        match self.pdf_full.take() {
            Some(sidebar) => {
                self.window.unfullscreen();
                self.toolbar.set_reveal_top_bars(true);
                self.editor_col.set_visible(true);
                self.split.set_show_sidebar(sidebar);
                self.pdf.set_fullscreen_button(false);
                self.editor.focus();
            }
            None => {
                self.pdf_full.set(Some(self.split.shows_sidebar()));
                self.split.set_show_sidebar(false);
                self.editor_col.set_visible(false);
                self.toolbar.set_reveal_top_bars(false);
                self.window.fullscreen();
                self.pdf.set_fullscreen_button(true);
            }
        }
    }

    fn show_sidebar(&self, name: &str) {
        self.split.set_show_sidebar(true);
        self.sections.set_active_name(Some(name));
    }

    fn fill_outline(&self, outline: &[Section]) {
        while let Some(child) = self.outline_list.first_child() {
            self.outline_list.remove(&child);
        }
        let min = outline.iter().map(|s| s.level).min().unwrap_or(0);
        for section in outline {
            let depth = (section.level - min) as i32;
            let label = gtk::Label::builder()
                .label(&section.title)
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .margin_start(depth * 14)
                .tooltip_text(format!("{}:{}", section.file.display(), section.line))
                .css_classes([format!("outline-depth-{}", depth.min(3))])
                .build();
            self.outline_list.append(&label);
        }
    }

    fn forward_sync(self: &Rc<Self>) {
        let Some(rel) = self.editor.current() else { return };
        if !self.pdf.has_document() {
            return;
        }
        let line = self.editor.cursor_line();
        let p = self.project.borrow().clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let pos = synctex::view(p.root.clone(), p.build_dir.clone(), p.pdf_path(), p.root.join(&rel), line).await;
            let Some(this) = weak.upgrade() else { return };
            match pos {
                Some(pos) => this.pdf.reveal(pos),
                None => this.toast(tr("SyncTeX could not find that line in the PDF")),
            }
        });
    }

}
