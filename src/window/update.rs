//! What is seen of the updates of rutex: a line in the welcome screen and in
//! Preferences, and a notice when there is something to say. Never a question.

use super::*;
use crate::update::{self, Outcome, PAGE, VERSION};

#[derive(Clone, PartialEq)]
enum State {
    Quiet,
    Checking,
    Latest,
    Downloading(String),
    /// The next time rutex opens it will be this one.
    Ready(String),
    /// There is this one, to be installed by hand.
    Manual(String),
    Failed(String),
}

/// Paints itself with the state; false when it is no longer there.
type Watcher = Box<dyn Fn() -> bool>;

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State::Quiet) };
    static WATCHERS: RefCell<Vec<Watcher>> = const { RefCell::new(Vec::new()) };
}

fn state() -> State {
    STATE.with_borrow(State::clone)
}

fn busy() -> bool {
    matches!(state(), State::Checking | State::Downloading(_))
}

fn set(state: State) {
    STATE.replace(state);
    WATCHERS.with_borrow_mut(|w| w.retain(|paint| paint()));
}

fn watch(paint: impl Fn() -> bool + 'static) {
    paint();
    WATCHERS.with_borrow_mut(|w| w.push(Box::new(paint)));
}

/// At startup, once the window is there and the first build is done or nearly.
pub fn begin() {
    // Trying things out is not the moment, unless it is this what is tried.
    if std::env::var_os("RUTEX_DEV").is_some() && std::env::var_os("RUTEX_UPDATES").is_none() {
        return;
    }
    glib::timeout_add_seconds_local(10, || {
        if latex::working() {
            return glib::ControlFlow::Continue; // one download at a time
        }
        if config::get().auto_update && !gio::NetworkMonitor::default().is_network_metered() {
            start(false);
        }
        glib::ControlFlow::Break
    });
}

/// Looks for a new version and leaves it ready. `asked`: by the user, who then
/// wants to know also that there is nothing or that it failed.
fn start(asked: bool) {
    if busy() || matches!(state(), State::Ready(_)) {
        return;
    }
    set(State::Checking);
    glib::spawn_future_local(async move {
        let failed = |e: String| set(if asked { State::Failed(e) } else { State::Quiet });
        let release = match gio::spawn_blocking(update::check).await.unwrap_or_else(|_| Err(String::new())) {
            Ok(Some(r)) => r,
            Ok(None) => return set(State::Latest),
            Err(e) => return failed(e),
        };
        let version = release.version.clone();
        set(State::Downloading(version.clone()));
        match gio::spawn_blocking(move || update::fetch(&release)).await.unwrap_or_else(|_| Err(String::new())) {
            Ok(Outcome::Ready) => {
                for_each_project(|pw| pw.toast(&trf("rutex {} is ready for the next time you open it", &[&version])));
                set(State::Ready(version));
            }
            Ok(Outcome::Manual) => {
                tell(&version);
                set(State::Manual(version));
            }
            Err(e) => failed(e),
        }
    });
}

/// Says it once for each version, not every time rutex opens.
fn tell(version: &str) {
    if config::get().update_told == version {
        return;
    }
    let told = Cell::new(false);
    for_each_project(|pw| {
        let toast = adw::Toast::builder().title(glib::markup_escape_text(&trf("rutex {} is available", &[&version]))).button_label(tr("See it")).timeout(10).build();
        let window = pw.window.clone();
        toast.connect_button_clicked(move |_| open_page(&window));
        pw.toasts.add_toast(toast);
        told.set(true);
    });
    if told.get() {
        config::update(|c| c.update_told = version.to_string());
    }
}

fn open_page(window: &impl IsA<gtk::Window>) {
    gtk::UriLauncher::new(PAGE).launch(Some(window), gio::Cancellable::NONE, |_| {});
}

/// "Version 0.4.0", and whether there is another one, for the welcome screen.
pub(super) fn version_label() -> gtk::Label {
    let label = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["dim-label", "caption"]).build();
    let weak = label.downgrade();
    watch(move || {
        let Some(label) = weak.upgrade() else { return false };
        let version = trf("Version {}", &[&VERSION]);
        match state() {
            State::Ready(v) => label.set_label(&format!("{version} → {v}")),
            State::Manual(v) => label.set_markup(&format!("{version} · <a href=\"{PAGE}\">{}</a>", glib::markup_escape_text(&trf("{} is available", &[&v])))),
            _ => label.set_label(&version),
        }
        label.set_tooltip_text(matches!(state(), State::Ready(_)).then(|| tr("The new version opens the next time")));
        true
    });
    label
}

/// Group for Preferences.
pub fn preferences() -> adw::PreferencesGroup {
    let text = if update::place().is_some() { tr("New versions are downloaded in the background and open the next time") } else { tr("rutex tells you when there is a new version, to install it like you did with this one") };
    let auto = adw::SwitchRow::builder().title(tr("Automatic updates")).subtitle(text).active(config::get().auto_update).build();
    auto.connect_active_notify(|r| {
        config::update(|c| c.auto_update = r.is_active());
        if r.is_active() {
            start(false);
        }
    });
    let button = gtk::Button::builder().valign(gtk::Align::Center).build();
    button.connect_clicked(|b| match state() {
        State::Manual(_) => {
            if let Some(w) = b.root().and_downcast::<gtk::Window>() {
                open_page(&w);
            }
        }
        _ => start(true),
    });
    let row = adw::ActionRow::builder().title(format!("rutex {VERSION}")).build();
    row.add_suffix(&button);
    let (weak, b) = (row.downgrade(), button.downgrade());
    watch(move || {
        let (Some(row), Some(button)) = (weak.upgrade(), b.upgrade()) else { return false };
        let subtitle = match state() {
            State::Quiet => String::new(),
            State::Checking => tr("Looking for a new version…").to_string(),
            State::Latest => tr("It is the latest version").to_string(),
            State::Downloading(v) => trf("Downloading {}…", &[&v]),
            State::Ready(v) => trf("{} is ready for the next time you open it", &[&v]),
            State::Manual(v) => trf("{} is available", &[&v]),
            State::Failed(e) => e,
        };
        row.set_subtitle(&glib::markup_escape_text(&subtitle));
        button.set_label(if matches!(state(), State::Manual(_)) { tr("See it") } else { tr("Check now") });
        button.set_sensitive(!busy());
        button.set_visible(!matches!(state(), State::Ready(_)));
        true
    });
    let group = adw::PreferencesGroup::builder().title(tr("Updates")).build();
    group.add(&auto);
    group.add(&row);
    group
}
