//! The project window: how its pieces are laid out.
//!
//! ```text
//! ┌ sidebar ─────────┬ header: file · build · view · menu ───────────────┐
//! │ project ▾        ├ tabs ─────────────────────┬──────────────────────┤
//! │ [pages switcher] ├ formatting toolbar ───────┤                      │
//! │                  │ editor                    │ PDF                  │
//! │ files / outline… ├ problems (on demand) ─────┤                      │
//! │                  ├ status bar ───────────────┤                      │
//! └──────────────────┴───────────────────────────┴──────────────────────┘
//! ```

use super::*;
use crate::commands;
use crate::session::{Layout, Session};
use crate::ui::{self, Item};

/// Keeps the editor's share of the width when the window changes size (on a
/// tiling desktop the compositor decides it), and remembers a dragged divider.
fn proportional(paned: &gtk::Paned, ratio: Rc<Cell<f64>>) {
    let adjusting = Rc::new(Cell::new(false));
    // The ratio is over the whole width (max_position excludes the PDF's minimum).
    let total = |paned: &gtk::Paned| {
        let pdf_min = paned.end_child().filter(|c| c.is_visible()).map_or(0, |c| c.measure(gtk::Orientation::Horizontal, -1).0);
        (paned.max_position() + pdf_min) as f64
    };
    let both = |p: &gtk::Paned| p.max_position() > 300 && [p.start_child(), p.end_child()].iter().flatten().all(|c| c.is_visible());
    let (r, a) = (ratio.clone(), adjusting.clone());
    paned.connect_max_position_notify(move |paned| {
        if both(paned) {
            a.set(true);
            paned.set_position((total(paned) * r.get()) as i32);
            a.set(false);
        }
    });
    paned.connect_position_notify(move |paned| {
        if !adjusting.get() && both(paned) {
            ratio.set((paned.position() as f64 / total(paned)).clamp(0.2, 0.8));
        }
    });
}

fn project_button(name: &str) -> gtk::MenuButton {
    let row = gtk::Box::builder().spacing(6).build();
    row.append(&gtk::Label::builder().label(name).ellipsize(gtk::pango::EllipsizeMode::Middle).css_classes(["heading"]).build());
    row.append(&gtk::Image::builder().icon_name("rx-chevron-down-symbolic").pixel_size(11).css_classes(["dim-label"]).build());
    gtk::MenuButton::builder().child(&row).css_classes(["flat", "project-button"]).build()
}

/// Header of a sidebar page: small title and its buttons.
fn pane_header(title: &str, buttons: &[&gtk::Widget]) -> gtk::Box {
    let b = gtk::Box::builder().spacing(2).css_classes(["pane-header"]).build();
    b.append(&gtk::Label::builder().label(title).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["sidebar-title"]).build());
    for w in buttons {
        b.append(*w);
    }
    b
}

fn placeholder(icon: &str, title: &str, text: &str) -> gtk::Box {
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).margin_top(36).margin_start(18).margin_end(18).css_classes(["empty-pane"]).build();
    b.append(&gtk::Image::builder().icon_name(icon).pixel_size(28).margin_bottom(4).build());
    b.append(&gtk::Label::builder().label(title).wrap(true).justify(gtk::Justification::Center).css_classes(["heading"]).build());
    b.append(&gtk::Label::builder().label(text).wrap(true).justify(gtk::Justification::Center).css_classes(["caption"]).build());
    b
}

fn vertical() -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, 0)
}

fn list(class: &str) -> gtk::ListBox {
    gtk::ListBox::builder().css_classes(["navigation-sidebar", class]).build()
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().child(child).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build()
}

impl ProjectWindow {
    pub(super) fn new(app: &adw::Application, project: Project, first: Option<&Path>) -> Rc<ProjectWindow> {
        let session = Session::load(&project.root);
        let data = SharedData::default();
        let editor = Editor::new(project.root.clone(), data.clone());
        let pdf = PdfView::new();

        // --- Sidebar ---
        let project_btn = project_button(&project.name());
        project_btn.set_tooltip_text(Some(&tilde(&project.root)));
        let sync_btn = ui::command_button("win.sync");
        sync_btn.set_visible(false); // only for projects in a Git repository with a remote
        let side_header = adw::HeaderBar::builder().show_title(false).build();
        side_header.pack_start(&project_btn);
        side_header.pack_end(&sync_btn);

        let sections = adw::ToggleGroup::builder().css_classes(["flat", "sidebar-switcher"]).homogeneous(true).hexpand(true).build();
        for (name, action, icon) in [
            ("files", "win.show-files", "rx-files-symbolic"),
            ("outline", "win.show-outline", "rx-outline-symbolic"),
            ("search", "win.find-in-project", "rx-search-symbolic"),
            ("library", "win.show-library", "rx-library-symbolic"),
            ("notes", "win.show-notes", "rx-checklist-symbolic"),
        ] {
            sections.add(adw::Toggle::builder().name(name).icon_name(icon).tooltip(commands::tooltip(action)).build());
        }
        let page = session.page.as_deref().filter(|p| ["files", "outline", "library", "notes"].contains(p)).unwrap_or("files");
        sections.set_active_name(Some(page));

        let tree = FileTree::new(project.root.clone(), project.main.clone());
        let new_file = ui::command_button("win.new-file");
        let new_folder = gtk::Button::builder()
            .icon_name("rx-folder-new-symbolic")
            .tooltip_text(tr("New folder"))
            .action_name("win.tree-new-folder")
            .action_target(&"".to_variant())
            .css_classes(["flat"])
            .build();
        let files_pane = vertical();
        files_pane.append(&pane_header(tr("Files"), &[new_file.upcast_ref(), new_folder.upcast_ref()]));
        files_pane.append(&tree.widget);

        let outline_list = list("outline");
        outline_list.set_placeholder(Some(&placeholder("rx-outline-symbolic", tr("No sections yet"), tr("Chapters and sections show up here as you write \\section{…}"))));
        let outline_pane = vertical();
        outline_pane.append(&pane_header(tr("Outline"), &[]));
        outline_pane.append(&scrolled(&outline_list));

        let (search_pane, search) = Self::search_pane();

        let library_filter = gtk::SearchEntry::builder().placeholder_text(tr("Filter")).hexpand(true).build();
        let library_list = list("library");
        library_list.set_placeholder(Some(&placeholder("rx-library-symbolic", tr("No references"), tr("Add one from its DOI or arXiv id: it goes to your .bib file"))));
        let add_ref = ui::command_button("win.add-reference");
        add_ref.set_icon_name("rx-add-symbolic");
        let library_pane = vertical();
        library_pane.append(&pane_header(tr("References"), &[add_ref.upcast_ref()]));
        let filter_box = gtk::Box::builder().css_classes(["pane-filter"]).build();
        filter_box.append(&library_filter);
        library_pane.append(&filter_box);
        library_pane.append(&scrolled(&library_list));

        let notes_list = list("notes");
        notes_list.set_placeholder(Some(&placeholder("rx-ok-symbolic", tr("Nothing pending"), tr("“% TODO: …” comments and \\todo{…} notes are collected here"))));
        let add_note = ui::command_button("win.insert-note");
        add_note.set_icon_name("rx-add-symbolic");
        let notes_pane = vertical();
        notes_pane.append(&pane_header(tr("Notes"), &[add_note.upcast_ref()]));
        notes_pane.append(&scrolled(&notes_list));

        let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).transition_duration(120).vexpand(true).build();
        stack.add_named(&files_pane, Some("files"));
        stack.add_named(&outline_pane, Some("outline"));
        stack.add_named(&search_pane, Some("search"));
        stack.add_named(&library_pane, Some("library"));
        stack.add_named(&notes_pane, Some("notes"));
        sections.bind_property("active-name", &stack, "visible-child-name").sync_create().build();

        let switcher_box = gtk::Box::builder().css_classes(["sidebar-switcher-box"]).build();
        switcher_box.append(&sections);
        let side = adw::ToolbarView::builder().content(&stack).css_classes(["rutex-sidebar"]).build();
        side.add_top_bar(&side_header);
        side.add_top_bar(&switcher_box);

        // --- Header ---
        let header = adw::HeaderBar::new();
        let sidebar_btn = gtk::ToggleButton::builder().icon_name("rx-sidebar-symbolic").active(true).tooltip_text(commands::tooltip("win.toggle-sidebar")).css_classes(["flat"]).build();
        header.pack_start(&sidebar_btn);
        // With the sidebar hidden the project menu moves here.
        let project_btn2 = project_button(&project.name());
        project_btn2.set_visible(false);
        header.pack_start(&project_btn2);
        let insert_btn = gtk::MenuButton::builder().icon_name("rx-add-symbolic").tooltip_text(tr("Insert an image, a table, a symbol or a reference")).css_classes(["flat"]).build();
        ui::attach_menu(&insert_btn, menus::insert_items);
        header.pack_start(&insert_btn);

        // The open file; pressing it goes to any other.
        let title_label = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::Middle).css_classes(["title-file"]).build();
        let title_dir = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::Start).css_classes(["title-dir"]).build();
        let title_box = gtk::Box::builder().spacing(7).halign(gtk::Align::Center).build();
        title_box.append(&gtk::Image::builder().icon_name("rx-search-symbolic").pixel_size(13).css_classes(["dim-label"]).build());
        title_box.append(&title_dir);
        title_box.append(&title_label);
        let title = gtk::Button::builder().child(&title_box).action_name("win.palette").tooltip_text(commands::tooltip("win.palette")).css_classes(["flat", "command-center"]).build();
        header.set_title_widget(Some(&title));

        let menu_btn = gtk::MenuButton::builder().icon_name("rx-menu-symbolic").primary(true).tooltip_text(tr("Main menu")).css_classes(["flat"]).build();
        ui::attach_menu(&menu_btn, menus::app_items);
        let view_btn = gtk::MenuButton::builder().icon_name("rx-split-symbolic").tooltip_text(tr("View")).css_classes(["flat"]).build();
        ui::attach_menu(&view_btn, menus::view_items);

        // Result of the last build; opens the problems panel.
        let spinner = adw::Spinner::builder().visible(false).build();
        let status_icon = gtk::Image::from_icon_name("rx-ok-symbolic");
        let status = gtk::Label::new(Some(tr("Ready")));
        let status_box = gtk::Box::builder().spacing(6).build();
        status_box.append(&spinner);
        status_box.append(&status_icon);
        status_box.append(&status);
        let issues_btn = gtk::ToggleButton::builder().child(&status_box).tooltip_text(commands::tooltip("win.toggle-issues")).css_classes(["flat", "compile-status"]).build();

        let compile_btn = gtk::Button::builder().icon_name("rx-play-symbolic").tooltip_text(commands::tooltip("win.compile")).action_name("win.compile").build();
        let build_menu = gtk::MenuButton::builder().icon_name("rx-chevron-down-symbolic").tooltip_text(tr("Build options")).build();
        ui::attach_menu(&build_menu, menus::build_items);
        let build_box = gtk::Box::builder().css_classes(["linked", "build-button"]).valign(gtk::Align::Center).build();
        build_box.append(&compile_btn);
        build_box.append(&build_menu);

        header.pack_end(&menu_btn);
        header.pack_end(&view_btn);
        header.pack_end(&build_box);
        header.pack_end(&issues_btn);

        // --- Problems ---
        let issues_list = gtk::ListBox::builder().css_classes(["issues"]).build();
        issues_list.set_placeholder(Some(&placeholder("rx-ok-symbolic", tr("No problems"), "")));
        let output = gtk::TextView::builder().editable(false).monospace(true).wrap_mode(gtk::WrapMode::WordChar).left_margin(12).right_margin(12).top_margin(8).bottom_margin(8).build();
        let issues_stack = gtk::Stack::new();
        issues_stack.add_titled(&gtk::ScrolledWindow::builder().child(&issues_list).build(), Some("issues"), tr("Problems"));
        issues_stack.add_titled(&gtk::ScrolledWindow::builder().child(&output).build(), Some("output"), tr("Compiler output"));
        issues_stack.set_vexpand(true);
        let issues_tabs = adw::InlineViewSwitcher::builder().css_classes(["flat"]).halign(gtk::Align::Start).build();
        let issues_view = adw::ViewStack::new();
        for (child, name, title) in [(issues_stack.first_child().unwrap(), "issues", tr("Problems")), (issues_stack.last_child().unwrap(), "output", tr("Compiler output"))] {
            issues_stack.remove(&child);
            issues_view.add_titled(&child, Some(name), title);
        }
        issues_view.set_vexpand(true);
        issues_tabs.set_stack(Some(&issues_view));
        let close_issues = gtk::Button::builder().icon_name("rx-close-symbolic").tooltip_text(tr("Close")).css_classes(["flat"]).halign(gtk::Align::End).hexpand(true).action_name("win.toggle-issues").build();
        let panel_header = gtk::Box::builder().css_classes(["panel-header"]).build();
        panel_header.append(&issues_tabs);
        panel_header.append(&close_issues);
        let panel = gtk::Box::builder().orientation(gtk::Orientation::Vertical).height_request(220).css_classes(["issues-panel"]).build();
        panel.append(&panel_header);
        panel.append(&issues_view);
        // vexpand(false) explícito: si no, el revealer hereda el vexpand de su
        // contenido incluso oculto y le roba medio alto al editor.
        let issues_revealer = gtk::Revealer::builder().child(&panel).transition_type(gtk::RevealerTransitionType::SlideUp).vexpand(false).build();

        // --- Status bar ---
        let engine_label = gtk::Label::new(None);
        let words_label = gtk::Label::new(None);
        let words_popover = gtk::Popover::builder().css_classes(["words-popover"]).build();
        let words_btn = gtk::MenuButton::builder().child(&words_label).popover(&words_popover).css_classes(["flat", "status-item"]).tooltip_text(tr("Words per chapter and goal")).build();
        let spell_label = gtk::Label::new(None);
        let spell_box = gtk::Box::builder().spacing(5).build();
        spell_box.append(&gtk::Image::builder().icon_name("rx-spelling-symbolic").pixel_size(13).build());
        spell_box.append(&spell_label);
        let spell_btn = gtk::MenuButton::builder().child(&spell_box).css_classes(["flat", "status-item"]).tooltip_text(tr("Spelling: click to change the language or turn it off")).build();
        ui::attach_menu(&spell_btn, || {
            let mut items = vec![Item::Cmd("app.spellcheck"), Item::Separator, Item::Header(tr("Spelling language").into())];
            for (code, name) in [("auto", tr("Same as the document")), ("en_US", "English (US)"), ("en_GB", "English (UK)"), ("es_ES", "Español")] {
                items.push(Item::action("rx-language-symbolic", name, "app.spell-lang", code));
            }
            items
        });
        let position_btn = gtk::Button::builder().child(&editor.position_label).action_name("win.goto-line").tooltip_text(commands::tooltip("win.goto-line")).css_classes(["flat", "status-item"]).build();
        let statusbar = gtk::Box::builder().spacing(4).css_classes(["statusbar"]).build();
        statusbar.append(&position_btn);
        statusbar.append(&editor.vim_label);
        statusbar.append(&gtk::Box::builder().hexpand(true).build());
        // Always in sight while the project is shared, and one click from stopping.
        let phone_btn = gtk::Button::builder()
            .child(&adw::ButtonContent::builder().icon_name("rx-phone-symbolic").label(tr("On the phone")).build())
            .action_name("win.phone")
            .css_classes(["flat", "status-item", "sharing"])
            .visible(false)
            .build();
        statusbar.append(&phone_btn);
        statusbar.append(&spell_btn);
        statusbar.append(&words_btn);
        statusbar.append(&engine_label);

        // --- Editor column | PDF ---
        let missing_banner = adw::Banner::builder().revealed(false).build();
        let editor_col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["editor-column"]).build();
        editor_col.append(&missing_banner);
        editor_col.append(&editor.widget);
        editor_col.append(&issues_revealer);
        editor_col.append(&statusbar);
        let main = gtk::Paned::builder().start_child(&editor_col).end_child(&pdf.widget).shrink_start_child(false).shrink_end_child(false).build();
        let ratio = Rc::new(Cell::new(session.ratio.unwrap_or(0.52)));
        proportional(&main, ratio.clone());

        let content = adw::ToolbarView::builder().content(&main).build();
        content.add_top_bar(&header);
        let split = adw::OverlaySplitView::builder()
            .sidebar(&side)
            .content(&content)
            .min_sidebar_width(220.0)
            .max_sidebar_width(300.0)
            .sidebar_width_fraction(0.17)
            .show_sidebar(session.sidebar.unwrap_or(true))
            .build();
        split.bind_property("show-sidebar", &sidebar_btn, "active").bidirectional().sync_create().build();
        split.bind_property("show-sidebar", &project_btn2, "visible").invert_boolean().sync_create().build();

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&split));

        let math = crate::mathpreview::MathPreview::new(project.root.clone(), &project.build_dir);
        editor.set_math_preview(math.clone());
        editor.set_main(&project.main);
        let history = crate::history::git_available().then(|| Arc::new(History::for_project(&project.root, &project.build_dir)));
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title(format!("{} — rutex", project.name()))
            .default_width(1500)
            .default_height(920)
            .width_request(480)
            .height_request(360)
            .content(&toasts)
            .build();
        // Narrow windows (half a screen): the sidebar floats over the text and
        // the build status keeps only its icon.
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 1000px").unwrap());
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        narrow.add_setter(&status, "visible", Some(&false.to_value()));
        window.add_breakpoint(narrow);
        // A quarter of the screen: text or PDF, one at a time.
        let compact = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 700px").unwrap());
        compact.add_setter(&split, "collapsed", Some(&true.to_value()));
        compact.add_setter(&status, "visible", Some(&false.to_value()));
        compact.add_setter(&title, "visible", Some(&false.to_value()));
        window.add_breakpoint(compact.clone());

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
            compile_btn,
            sync_btn,
            view_btn,
            engine_label,
            words_label,
            words_popover,
            word_count: RefCell::default(),
            spell_label,
            title_label,
            title_dir,
            issues_revealer,
            issues_list,
            issues_view,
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
            library_list,
            library_filter,
            library_shown: RefCell::default(),
            notes_list,
            search,
            search_hits: RefCell::default(),
            search_generation: Cell::new(0),
            sections,
            split,
            toolbar: content,
            editor_col,
            statusbar,
            ratio,
            layout: Cell::new(Layout::default()),
            compact: Cell::new(false),
            phone: RefCell::default(),
            phone_edit: Cell::new(false),
            phone_btn,
            focus_mode: Cell::new(None),
            pdf_full: Cell::new(None),
            history,
            math,
            baseline: RefCell::default(),
        });

        for b in [&project_btn, &project_btn2] {
            let weak = Rc::downgrade(&this);
            ui::attach_menu(b, move || weak.upgrade().map(|t| t.project_items()).unwrap_or_default());
        }
        this.issues_btn.bind_property("active", &this.issues_revealer, "reveal-child").sync_create().build();
        this.editor.set_vim(config::get().vim);
        this.connect_signals();
        this.add_actions();
        this.set_layout(session.layout);
        for (signal, on) in [("apply", true), ("unapply", false)] {
            let weak = Rc::downgrade(&this);
            compact.connect_local(signal, false, move |_| {
                if let Some(this) = weak.upgrade().filter(|t| t.focus_mode.get().is_none() && t.pdf_full.get().is_none()) {
                    this.compact.set(on);
                    this.set_layout(this.layout.get());
                }
                None
            });
        }

        // The files that were open, then the one asked for (or the last used).
        for (rel, line) in &session.files {
            if this.editor.open(rel).is_ok() {
                this.editor.restore_line(rel, *line);
            }
        }
        let main_file = this.project.borrow().main.clone();
        let wanted = first.map(Path::to_path_buf).or(session.current.filter(|c| session.files.iter().any(|(f, _)| f == c))).unwrap_or(main_file);
        this.open_file(&wanted);
        this.editor.focus();
        if let Some(z) = session.pdf_zoom {
            this.pdf.set_zoom(z);
        }
        if let Some(at) = session.pdf_at {
            this.pdf.restore_position(at);
        }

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

    fn search_pane() -> (gtk::Box, SearchUi) {
        let entry = gtk::SearchEntry::builder().placeholder_text(tr("Search")).hexpand(true).width_chars(8).build();
        let toggle = |label: &str, tip: &str| gtk::ToggleButton::builder().label(label).tooltip_text(tip).css_classes(["flat", "search-option"]).build();
        let (case, word) = (toggle("Aa", tr("Match case")), toggle("ab|", tr("Whole word")));
        let find_row = gtk::Box::builder().spacing(2).build();
        find_row.append(&entry);
        find_row.append(&case);
        find_row.append(&word);
        let replace = gtk::Entry::builder().placeholder_text(tr("Replace with")).hexpand(true).width_chars(8).build();
        let replace_btn = gtk::Button::builder().icon_name("rx-replace-symbolic").tooltip_text(tr("Replace all (a version is saved first)")).css_classes(["flat"]).sensitive(false).build();
        let replace_row = gtk::Box::builder().spacing(2).build();
        replace_row.append(&replace);
        replace_row.append(&replace_btn);
        let summary = gtk::Label::builder().xalign(0.0).css_classes(["dim-label", "caption"]).build();
        let results = list("search-results");
        let controls = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).css_classes(["pane-filter"]).build();
        controls.append(&find_row);
        controls.append(&replace_row);
        controls.append(&summary);
        let pane = vertical();
        pane.append(&pane_header(tr("Find in project"), &[]));
        pane.append(&controls);
        pane.append(&scrolled(&results));
        (pane, SearchUi { entry, case, word, replace, replace_btn, summary, results })
    }

    /// Editor and PDF side by side, or only one of them.
    pub(super) fn set_layout(&self, layout: Layout) {
        self.layout.set(layout);
        let layout = if self.compact.get() && layout == Layout::Split { Layout::Editor } else { layout };
        self.editor_col.set_visible(layout != Layout::Pdf);
        self.pdf.widget.set_visible(layout != Layout::Editor);
        self.view_btn.set_icon_name(match layout {
            Layout::Split => "rx-split-symbolic",
            Layout::Editor => "rx-editor-only-symbolic",
            Layout::Pdf => "rx-pdf-only-symbolic",
        });
        if let Some(a) = self.window.lookup_action("layout").and_downcast::<gio::SimpleAction>() {
            a.set_state(&layout.id().to_variant());
        }
    }

    /// Only the text: no panels, no toolbars, the line being written centered.
    pub(super) fn toggle_focus_mode(&self) {
        let on = match self.focus_mode.take() {
            Some((sidebar, layout)) => {
                self.set_layout(layout);
                self.split.set_show_sidebar(sidebar);
                false
            }
            None => {
                self.focus_mode.set(Some((self.split.shows_sidebar(), self.layout.get())));
                self.set_layout(Layout::Editor);
                self.split.set_show_sidebar(false);
                self.issues_btn.set_active(false);
                true
            }
        };
        self.toolbar.set_reveal_top_bars(!on);
        self.statusbar.set_visible(!on);
        self.editor.set_focus_mode(on);
        if on {
            self.window.fullscreen();
            self.toast(tr("Focus mode — Esc or F8 to leave"));
        } else {
            self.window.unfullscreen();
        }
        self.editor.focus();
    }

    /// Remembers how the window looks for the next time.
    pub(super) fn save_session(&self) {
        // Focus mode and the fullscreen PDF are passing states.
        let (sidebar, layout) = match (self.focus_mode.get(), self.pdf_full.get()) {
            (Some(prev), _) => prev,
            (None, Some(sidebar)) => (sidebar, self.layout.get()),
            _ => (self.split.shows_sidebar(), self.layout.get()),
        };
        let session = Session {
            files: self.editor.open_lines(),
            current: self.editor.current(),
            sidebar: Some(sidebar || self.split.is_collapsed()),
            page: self.sections.active_name().map(|n| n.to_string()),
            layout,
            ratio: Some(self.ratio.get()),
            pdf_zoom: Some(self.pdf.zoom_level()),
            pdf_at: self.pdf.position(),
        };
        session.save(&self.project.borrow().root);
    }
}
