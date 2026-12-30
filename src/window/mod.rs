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
use crate::config;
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
use crate::palette;
use crate::session::Layout;
use crate::project::Project;
use crate::synctex;
use crate::i18n::{counted, tr, trf};

mod build;
mod cite;
mod files;
pub mod latex;
mod menus;
mod panels;
mod phone;
mod search;
mod share;
mod shell;
pub mod update;
mod welcome;

use welcome::show_welcome;

thread_local! {
    static PROJECTS: RefCell<Vec<Rc<ProjectWindow>>> = const { RefCell::new(Vec::new()) };
    static WELCOME: RefCell<Option<glib::WeakRef<adw::ApplicationWindow>>> = const { RefCell::new(None) };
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

    let theme = gio::SimpleAction::new_stateful("theme", Some(glib::VariantTy::STRING), &crate::theme::current_id().to_variant());
    theme.connect_activate(|action, param| {
        let Some(id) = param.and_then(|p| p.get::<String>()) else { return };
        action.set_state(&id.to_variant());
        config::update(|c| c.theme = id);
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
        newproject::show(&win, 0, move |root| open_project(&a, &root, false));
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

    let open_path = gio::SimpleAction::new("open-path", Some(glib::VariantTy::STRING));
    let weak = app.downgrade();
    open_path.connect_activate(move |_, param| {
        if let (Some(app), Some(path)) = (weak.upgrade(), param.and_then(|p| p.get::<String>())) {
            open_project(&app, Path::new(&path), false);
        }
    });
    app.add_action(&open_path);

    // On/off settings: the action flips the setting and applies it everywhere.
    let toggle = |name: &'static str, get: fn() -> bool, flip: fn(&mut config::Config), change: fn() -> Change| {
        let action = gio::SimpleAction::new_stateful(name, None, &get().to_variant());
        let weak = app.downgrade();
        action.connect_activate(move |_, _| {
            config::update(flip);
            if let Some(app) = weak.upgrade() {
                apply_change(&app, change());
            }
        });
        app.add_action(&action);
    };
    toggle("vim", || config::get().vim, |c| c.vim = !c.vim, || Change::Vim(config::get().vim));
    toggle("spellcheck", || config::get().spellcheck, |c| c.spellcheck = !c.spellcheck, || Change::Spelling);
    toggle("toolbar", || config::get().toolbar, |c| c.toolbar = !c.toolbar, || Change::Toolbar);
    toggle("autocompile", || config::get().autocompile, |c| c.autocompile = !c.autocompile, || Change::Autocompile);
    toggle("pdf-dark", || config::get().pdf_dark, |c| c.pdf_dark = !c.pdf_dark, || Change::PdfDark);
    for (name, step) in [("font-larger", 1i32), ("font-smaller", -1)] {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(move |_, _| {
            config::update(|c| c.font_size = c.font_size.saturating_add_signed(step).clamp(7, 32));
            crate::theme::apply_font();
        });
        app.add_action(&action);
    }

    let about = gio::SimpleAction::new("about", None);
    let weak = app.downgrade();
    about.connect_activate(move |_, _| {
        if let Some(win) = weak.upgrade().and_then(|a| a.active_window()) {
            prefs::about(&win);
        }
    });
    app.add_action(&about);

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
    let cfg = config::get();
    for (name, value) in [
        ("vim", cfg.vim.to_variant()),
        ("spellcheck", cfg.spellcheck.to_variant()),
        ("spell-lang", cfg.spell_lang.to_variant()),
        ("toolbar", cfg.toolbar.to_variant()),
        ("autocompile", cfg.autocompile.to_variant()),
        ("pdf-dark", cfg.pdf_dark.to_variant()),
        ("theme", crate::theme::current_id().to_variant()),
    ] {
        if let Some(a) = app.lookup_action(name).and_downcast::<gio::SimpleAction>() {
            a.set_state(&value);
        }
    }
    match change {
        Change::Language => {
            crate::i18n::set_spanish(config::get().spanish);
            // Fuera del manejador del diálogo, que se destruye con su ventana.
            let app = app.clone();
            glib::idle_add_local_once(move || rebuild_windows(&app));
        }
        Change::Theme => crate::theme::apply(),
        Change::Font => crate::theme::apply_font(),
        Change::Wrap(on) => for_each_project(|pw| pw.editor.set_wrap(on)),
        Change::Autopairs(on) => for_each_project(|pw| pw.editor.set_autopairs(on)),
        Change::Vim(on) => for_each_project(|pw| pw.editor.set_vim(on)),
        Change::Toolbar => for_each_project(|pw| pw.editor.set_toolbar(cfg.toolbar)),
        Change::PdfDark => for_each_project(|pw| {
            pw.pdf.set_dark_button(config::get().pdf_dark);
            pw.pdf.refresh_colors();
        }),
        Change::Autocompile => {}
        Change::Spelling => for_each_project(|pw| {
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
    let Ok(canon) = crate::platform::canonical(path) else {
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
            // A folder reopens what was open last; a file asks for itself.
            let pw = ProjectWindow::new(app, project, canon.is_file().then_some(first.as_path()));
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
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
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
    /// The user asked to stop it: its result does not count.
    stopped: bool,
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
    compile_btn: gtk::Button,
    sync_btn: gtk::Button,
    view_btn: gtk::MenuButton,
    engine_label: gtk::Label,
    words_label: gtk::Label,
    words_popover: gtk::Popover,
    word_count: RefCell<Option<compiler::WordCount>>,
    spell_label: gtk::Label,
    title_label: gtk::Label,
    title_dir: gtk::Label,
    issues_revealer: gtk::Revealer,
    issues_list: gtk::ListBox,
    issues_view: adw::ViewStack,
    output: gtk::TextView,
    issues: RefCell<Vec<ShownIssue>>,
    badboxes: RefCell<Vec<ShownIssue>>,
    missing_banner: adw::Banner,
    install_command: RefCell<String>,
    packages: RefCell<latex::Packages>,
    /// The next build has to start over: there are packages that weren't there.
    force_build: Cell<bool>,
    compile: RefCell<CompileState>,
    autosave: RefCell<Option<glib::SourceId>>,
    pdf_mtime: Cell<Option<SystemTime>>,
    data: SharedData,
    index_generation: Cell<u64>,
    outline_list: gtk::ListBox,
    library_list: gtk::ListBox,
    library_filter: gtk::SearchEntry,
    /// Entries on screen, in the order of the list.
    library_shown: RefCell<Vec<index::BibEntry>>,
    notes_list: gtk::ListBox,
    search: SearchUi,
    search_hits: RefCell<Vec<Option<crate::search::Hit>>>,
    search_generation: Cell<u64>,
    sections: adw::ToggleGroup,
    split: adw::OverlaySplitView,
    toolbar: adw::ToolbarView,
    editor_col: gtk::Box,
    statusbar: gtk::Box,
    /// Share of the width the editor takes.
    ratio: Rc<Cell<f64>>,
    layout: Cell<Layout>,
    /// The window is too narrow for the text and the PDF side by side.
    compact: Cell<bool>,
    /// The project shared with the phone, while it is (see phone.rs).
    phone: RefCell<Option<crate::phone::Server>>,
    phone_edit: Cell<bool>,
    /// While it is shared, tells when the computer changes network.
    phone_network: RefCell<Option<glib::SignalHandlerId>>,
    /// A PDF with changes is being built.
    comparing: Cell<bool>,
    phone_btn: gtk::Button,
    /// Focus mode: what to go back to (sidebar shown, layout).
    focus_mode: Cell<Option<(bool, Layout)>>,
    /// Modo «PDF en grande»: guarda si la barra lateral estaba visible.
    pdf_full: Cell<Option<bool>>,
    /// Local version history (None if git is not installed).
    history: Option<Arc<History>>,
    math: Rc<crate::mathpreview::MathPreview>,
    /// History version the margin change bars compare against.
    baseline: RefCell<Option<String>>,
}

impl ProjectWindow {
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
                if let Some(this) = weak.upgrade() {
                    apply_change(&this.app, Change::PdfDark);
                }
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
            {
                if this.pdf_full.get().is_some() {
                    this.toggle_pdf_fullscreen();
                    return glib::Propagation::Stop;
                }
                // With Vim, Esc belongs to the editor (F8 leaves).
                if this.focus_mode.get().is_some() && !config::get().vim {
                    this.toggle_focus_mode();
                    return glib::Propagation::Stop;
                }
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
                let rel = this.editor.current();
                let name = rel.as_ref().and_then(|r| r.file_name()).map(|n| n.to_string_lossy().into_owned());
                this.title_label.set_label(name.as_deref().unwrap_or(tr("Search")));
                let dir = rel.as_ref().and_then(|r| r.parent()).map(|p| p.display().to_string()).unwrap_or_default();
                this.title_dir.set_label(&dir);
                this.title_dir.set_visible(!dir.is_empty());
                if let Some(rel) = this.editor.current() {
                    this.tree.select(&rel);
                }
            }
        });

        self.connect_search();
        self.connect_panels();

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
                this.stop_phone();
                this.save_session();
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

    fn add_actions(self: &Rc<Self>) {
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
        add("find", Box::new(|t| if t.pdf.has_focus() { t.pdf.find() } else { t.editor.find() }));
        add("pdf-copy", Box::new(|t| {
            if !t.pdf.copy() {
                t.toast(tr("Select some text in the PDF first"));
            }
        }));
        add("forward-sync", Box::new(|t| t.forward_sync()));
        add("goto-line", Box::new(|t| t.goto_line_dialog()));
        add("quick-open", Box::new(|t| t.palette(palette::Mode::Files)));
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
        add("export-zip", Box::new(|t| t.export_zip()));
        add("phone", Box::new(|t| t.show_phone()));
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
        add("toggle-sidebar", Box::new(|t| t.split.set_show_sidebar(!t.split.shows_sidebar())));
        add("palette", Box::new(|t| t.palette(palette::Mode::Everything)));
        add("goto-section", Box::new(|t| t.palette(palette::Mode::Sections)));
        add("show-library", Box::new(|t| {
            t.show_sidebar("library");
            t.library_filter.grab_focus();
        }));
        add("show-notes", Box::new(|t| t.show_sidebar("notes")));
        add("replace", Box::new(|t| t.editor.replace()));
        add("next-tab", Box::new(|t| t.editor.step_tab(1)));
        add("previous-tab", Box::new(|t| t.editor.step_tab(-1)));
        add("stop", Box::new(|t| t.stop_compiling()));
        add("focus-mode", Box::new(|t| t.toggle_focus_mode()));
        for (name, layout) in [("layout-split", Layout::Split), ("layout-editor", Layout::Editor), ("layout-pdf", Layout::Pdf)] {
            add(name, Box::new(move |t| t.set_layout(layout)));
        }
        add("reveal", Box::new(|t| {
            let root = t.project.borrow().root.clone();
            gtk::FileLauncher::new(Some(&gio::File::for_path(root))).launch(Some(&t.window), gio::Cancellable::NONE, |_| {});
        }));
        add("pdf-find", Box::new(|t| {
            if t.layout.get() == Layout::Editor {
                t.set_layout(Layout::Split);
            }
            t.pdf.find();
        }));
        add("pdf-page", Box::new(|t| t.goto_page_dialog()));
        for name in crate::keys::EDITS {
            add(name, Box::new(|t| t.editor.edit(name)));
        }
        add("insert-table", Box::new(|t| t.table_dialog()));
        add("insert-cite", Box::new(|t| t.cite_picker()));
        add("insert-ref", Box::new(|t| t.ref_picker()));
        self.window.lookup_action("stop").and_downcast::<gio::SimpleAction>().unwrap().set_enabled(false);

        let layout = gio::SimpleAction::new_stateful("layout", Some(glib::VariantTy::STRING), &"split".to_variant());
        let weak = Rc::downgrade(self);
        layout.connect_activate(move |_, param| {
            if let (Some(this), Some(id)) = (weak.upgrade(), param.and_then(|p| p.get::<String>())) {
                this.set_layout(Layout::parse(&id));
            }
        });
        self.window.add_action(&layout);
        let heading = gio::SimpleAction::new("heading", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        heading.connect_activate(move |_, param| {
            if let (Some(this), Some(cmd)) = (weak.upgrade(), param.and_then(|p| p.get::<String>())) {
                this.editor.heading(&cmd);
            }
        });
        self.window.add_action(&heading);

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
        add_path("pdf-source", Box::new(|t, _| t.pdf.source_at_menu()));
        add_path("cite-key", Box::new(|t, key| t.cite(&key.to_string_lossy())));
        add_path("show-key", Box::new(|t, key| t.show_key(&key.to_string_lossy())));
        add_path("copy-key", Box::new(|t, key| t.window.clipboard().set_text(&key.to_string_lossy())));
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

    /// Dictionary from the preferences or the language of the document.
    fn update_spell_language(&self) {
        let cfg = config::get();
        let p = self.project.borrow();
        let main_src = fs::read_to_string(p.root.join(&p.main)).unwrap_or_default();
        self.math.set_main(&main_src);
        let wanted = crate::spell::resolve(&cfg.spell_lang, self.data.borrow().index.language);
        let used = self.editor.set_spell_language(&wanted);
        match (cfg.spellcheck, used) {
            (false, _) => self.spell_label.set_label(tr("Spelling off")),
            (true, Some(code)) => self.spell_label.set_label(&crate::spell::display_name(&code)),
            (true, None) => self.spell_label.set_label(&trf("No dictionary for {} (install hunspell-{})", &[&wanted, &wanted.split('_').next().unwrap_or("")])),
        }
    }

    /// Recalcula esquema, etiquetas y bibliografía en un hilo aparte.
    fn refresh_index(self: &Rc<Self>) {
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
                this.update_spell_language();
                this.fill_library();
                this.fill_notes();
                this.update_phone();
            }
        });
    }

    /// Pantalla completa solo con el PDF (F11 / Esc).
    fn toggle_pdf_fullscreen(&self) {
        match self.pdf_full.take() {
            Some(sidebar) => {
                self.window.unfullscreen();
                self.toolbar.set_reveal_top_bars(true);
                self.set_layout(self.layout.get());
                self.split.set_show_sidebar(sidebar);
                self.pdf.set_fullscreen_button(false);
                self.editor.focus();
            }
            None => {
                self.pdf_full.set(Some(self.split.shows_sidebar()));
                self.split.set_show_sidebar(false);
                self.editor_col.set_visible(false);
                self.pdf.widget.set_visible(true);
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
        crate::ui::clear(&self.outline_list);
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
