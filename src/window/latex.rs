//! Installing LaTeX from rutex: the bar that tells how it goes, in every
//! window, and the packages that a build turns out to need.

use std::time::Instant;

use super::*;
use crate::missing;
use crate::tex::{self, Step};

#[derive(Clone)]
enum State {
    /// There is a TeX, or nobody has looked yet.
    Quiet,
    Missing,
    Working(Option<Step>),
    Done,
    Failed(String),
}

struct Bar {
    revealer: glib::WeakRef<gtk::Revealer>,
    icon: gtk::Image,
    title: gtk::Label,
    detail: gtk::Label,
    progress: gtk::ProgressBar,
    button: gtk::Button,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State::Quiet) };
    static BARS: RefCell<Vec<Bar>> = const { RefCell::new(Vec::new()) };
}

/// At startup: without a TeX, install it. Not on a connection paid by the
/// megabyte, nor if it was cancelled before: then there is a button.
pub fn begin() {
    if tex::available() {
        glib::timeout_add_seconds_local_once(3, repair);
        return;
    }
    if config::get().auto_tex && !gio::NetworkMonitor::default().is_network_metered() { start() } else { set(State::Missing) }
}

/// Adds what an earlier version of rutex could leave out of its own TeX.
fn repair() {
    let lacking = tex::lacking();
    if lacking.is_empty() || working() || gio::NetworkMonitor::default().is_network_metered() {
        return;
    }
    set(State::Working(Some(Step::Packages)));
    glib::spawn_future_local(async move {
        match gio::spawn_blocking(move || tex::repair(&lacking)).await {
            Ok(Ok(())) => ready(),
            // It will be tried the next time; there is a TeX meanwhile.
            _ => set(State::Quiet),
        }
    });
}

/// There is a new TeX, or more of it.
fn ready() {
    set(State::Done);
    for_each_project(|pw| {
        pw.force_build.set(true);
        pw.compile();
    });
    glib::timeout_add_seconds_local_once(5, || {
        if STATE.with_borrow(|s| matches!(s, State::Done)) {
            set(State::Quiet);
        }
    });
}

pub fn working() -> bool {
    STATE.with_borrow(|s| matches!(s, State::Working(_)))
}

pub fn start() {
    if working() {
        return;
    }
    config::update(|c| c.auto_tex = true);
    set(State::Working(None));
    let (tx, rx) = async_channel::unbounded();
    glib::spawn_future_local(async move {
        while let Ok(step) = rx.recv().await {
            if working() {
                set(State::Working(Some(step)));
            }
        }
    });
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(move || {
            tex::install(move |step| {
                let _ = tx.send_blocking(step);
            })
        })
        .await;
        match result.unwrap_or_else(|_| Err(String::new())) {
            Ok(true) => ready(),
            Ok(false) => {
                config::update(|c| c.auto_tex = false);
                set(State::Missing);
            }
            Err(e) => set(State::Failed(e)),
        }
    });
}

/// Deletes the TeX that rutex installed.
pub fn remove() {
    config::update(|c| c.auto_tex = false);
    glib::spawn_future_local(async {
        let _ = gio::spawn_blocking(tex::remove).await;
        set(if tex::available() { State::Quiet } else { State::Missing });
    });
}

fn set(state: State) {
    STATE.replace(state);
    BARS.with_borrow_mut(|bars| {
        bars.retain(|b| b.revealer.upgrade().is_some());
        bars.iter().for_each(paint);
    });
}

fn paint(bar: &Bar) {
    let Some(revealer) = bar.revealer.upgrade() else { return };
    let state = STATE.with_borrow(State::clone);
    let (icon, title, detail, button) = match &state {
        State::Quiet => {
            revealer.set_reveal_child(false);
            return;
        }
        State::Missing => ("rx-download-symbolic", tr("LaTeX is not installed"), tr("rutex can install it for you, without changing anything else in your system.").to_string(), tr("Install")),
        State::Working(step) => {
            let mb = |n: u64| n / 1_000_000;
            let detail = match step {
                None => tr("Connecting…").to_string(),
                Some(Step::Download(n, total)) => trf("Downloading: {} of {} MB. You can start writing meanwhile.", &[&mb(*n), &mb(*total)]),
                Some(Step::Unpack) => tr("Unpacking… It can take a few minutes.").to_string(),
                Some(Step::Packages) => tr("Adding fonts and packages…").to_string(),
            };
            ("rx-download-symbolic", tr("Installing LaTeX"), detail, tr("Cancel"))
        }
        State::Done => ("rx-ok-symbolic", tr("LaTeX is ready"), String::new(), ""),
        State::Failed(e) => ("rx-warning-symbolic", tr("LaTeX could not be installed"), e.clone(), tr("Try again")),
    };
    bar.icon.set_icon_name(Some(icon));
    bar.title.set_label(title);
    bar.detail.set_label(&detail);
    bar.detail.set_visible(!detail.is_empty());
    bar.button.set_label(button);
    // Once it is being unpacked there is little left to cancel.
    bar.button.set_visible(!button.is_empty() && !matches!(state, State::Working(Some(Step::Unpack | Step::Packages))));
    let call = matches!(state, State::Missing | State::Failed(_));
    if call { bar.button.add_css_class("suggested-action") } else { bar.button.remove_css_class("suggested-action") }
    bar.progress.set_visible(matches!(state, State::Working(_)));
    match &state {
        State::Working(Some(Step::Download(n, total))) => bar.progress.set_fraction(*n as f64 / (*total).max(1) as f64),
        // How long the rest takes is not known: that it moves tells it goes on.
        State::Working(Some(Step::Unpack | Step::Packages)) => pulse(&bar.progress),
        _ => bar.progress.set_fraction(0.0),
    }
    revealer.set_reveal_child(true);
}

/// Moves the bar from side to side while there is something to wait for.
fn pulse(progress: &gtk::ProgressBar) {
    if progress.has_css_class("pulsing") {
        return;
    }
    progress.add_css_class("pulsing");
    let weak = progress.downgrade();
    glib::timeout_add_local(Duration::from_millis(150), move || {
        let Some(progress) = weak.upgrade() else { return glib::ControlFlow::Break };
        if STATE.with_borrow(|s| matches!(s, State::Working(Some(Step::Unpack | Step::Packages)))) {
            progress.pulse();
            return glib::ControlFlow::Continue;
        }
        progress.remove_css_class("pulsing");
        glib::ControlFlow::Break
    });
}

/// The bar, for a window to put at its bottom.
pub(super) fn bar() -> gtk::Revealer {
    let icon = gtk::Image::builder().css_classes(["accent"]).pixel_size(20).build();
    let title = gtk::Label::builder().xalign(0.0).css_classes(["heading"]).build();
    let detail = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["dim-label", "caption"]).build();
    let progress = gtk::ProgressBar::builder().margin_top(6).build();
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).hexpand(true).valign(gtk::Align::Center).build();
    text.append(&title);
    text.append(&detail);
    text.append(&progress);
    let button = gtk::Button::builder().valign(gtk::Align::Center).build();
    button.connect_clicked(|_| if working() { tex::cancel() } else { start() });
    let row = gtk::Box::builder().spacing(14).css_classes(["latex-bar"]).build();
    row.append(&icon);
    row.append(&text);
    row.append(&button);
    let revealer = gtk::Revealer::builder().child(&row).transition_type(gtk::RevealerTransitionType::SlideUp).build();
    let bar = Bar { revealer: revealer.downgrade(), icon, title, detail, progress, button };
    paint(&bar);
    BARS.with_borrow_mut(|b| b.push(bar));
    revealer
}

/// What a project knows about packages it lacked.
#[derive(Default)]
pub(super) struct Packages {
    /// Files already looked for: they are not looked for twice.
    tried: std::collections::HashSet<String>,
    /// Of those, the ones no package has.
    unknown: std::collections::HashSet<String>,
    /// Last time something went wrong, such as having no connection.
    failed: Option<Instant>,
}

impl ProjectWindow {
    /// With rutex's own TeX: installs what the build lacked and compiles again.
    /// Tells whether it is on it.
    pub(super) fn add_missing_packages(self: &Rc<Self>, output: &str) -> bool {
        let project = self.project.borrow().clone();
        let sources: Vec<String> = project.files.iter().filter(|f| ["tex", "ltx", "sty", "cls"].iter().any(|e| crate::project::has_ext(f, e))).filter_map(|f| fs::read_to_string(project.root.join(f)).ok()).collect();
        // A chapter or an image that is not there is not in a package.
        let own = |f: &str| {
            if ["pdf", "png", "jpg", "jpeg", "eps", "svg", "bib", "csv", "dat", "txt"].iter().any(|e| crate::project::has_ext(Path::new(f), e)) {
                return true;
            }
            let stem = f.strip_suffix(".tex").unwrap_or(f);
            (f.ends_with(".tex") || !f.contains('.')) && !f.starts_with("tikzlibrary") && (f.contains('/') || sources.iter().any(|s| s.contains(&format!("{{{f}}}")) || s.contains(&format!("{{{stem}}}"))))
        };
        let wanted: Vec<String> = missing::wanted_files(output).into_iter().filter(|f| !own(f)).collect();
        let (tried, new): (Vec<String>, Vec<String>) = {
            let packages = self.packages.borrow();
            let recent = packages.failed.is_some_and(|t| t.elapsed() < Duration::from_secs(60));
            if recent && !wanted.is_empty() {
                return false; // the banner still says what happened
            }
            wanted.into_iter().partition(|f| packages.tried.contains(f))
        };
        if new.is_empty() {
            let typos: Vec<String> = tried.into_iter().filter(|f| self.packages.borrow().unknown.contains(f)).collect();
            self.show_unknown(&typos);
            return false;
        }

        self.missing_banner.set_revealed(false);
        self.compile.borrow_mut().running = true;
        self.set_status(Status::Busy, tr("Adding packages…"));
        let mut files = new;
        for f in sources.iter().flat_map(|s| missing::loaded_files(s)) {
            if !files.contains(&f) && !self.packages.borrow().tried.contains(&f) && !project.files.iter().any(|p| p.file_name().is_some_and(|n| *n == *f)) {
                files.push(f);
            }
        }
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                let files = tex::not_installed(files);
                tex::add_files(&files).map(|added| (files, added))
            })
            .await
            .unwrap_or_else(|_| Err(String::new()));
            let Some(this) = weak.upgrade() else { return };
            let stopped = std::mem::take(&mut *this.compile.borrow_mut()).stopped;
            match result {
                Ok((files, added)) => {
                    {
                        let mut p = this.packages.borrow_mut();
                        p.tried.extend(files);
                        p.unknown.extend(added.unknown);
                        p.failed = None;
                    }
                    if !added.packages.is_empty() {
                        this.force_build.set(true);
                        this.toast(&trf("Added to LaTeX: {}", &[&added.packages.join(", ")]));
                    }
                }
                Err(e) => {
                    this.packages.borrow_mut().failed = Some(Instant::now());
                    this.missing_banner.set_title(&glib::markup_escape_text(e.lines().next_back().unwrap_or_default()));
                    this.missing_banner.set_button_label(None);
                    this.missing_banner.set_revealed(true);
                }
            }
            if stopped { this.set_status(Status::Warning, tr("Stopped")) } else { this.compile() }
        });
        true
    }

    fn show_unknown(&self, files: &[String]) {
        self.missing_banner.set_title(&glib::markup_escape_text(&trf("{} is not in TeX Live: check the name", &[&files.join(", ")])));
        self.missing_banner.set_button_label(None);
        self.missing_banner.set_revealed(!files.is_empty());
    }
}
