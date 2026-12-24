//! Sharing the project with the phone: the dialog with the code to scan, and
//! what the phone asks this window for (see phone.rs for the server).

use super::*;
use crate::phone::{Ask, Saved, Server, State};

fn key_file() -> PathBuf {
    glib::user_data_dir().join("rutex").join("phone-key")
}

/// The key is kept so that a home screen icon in the phone keeps working.
fn key(renew: bool) -> std::io::Result<String> {
    let file = key_file();
    if !renew && let Some(k) = fs::read_to_string(&file).ok().filter(|k| k.len() == 32 && k.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Ok(k);
    }
    let key = crate::phone::new_key()?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(&file)?, key.as_bytes())?;
    Ok(key)
}

/// The command that lets the phone in, if this computer has a firewall on.
fn firewall_command(ip: std::net::Ipv4Addr, port: u16) -> Option<String> {
    let [a, b, c, _] = ip.octets();
    if fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|s| s.lines().any(|l| l.trim() == "ENABLED=yes")) {
        return Some(format!("sudo ufw allow from {a}.{b}.{c}.0/24 to any port {port} proto tcp"));
    }
    Path::new("/run/firewalld").exists().then(|| format!("sudo firewall-cmd --add-port={port}/tcp"))
}

impl ProjectWindow {
    pub(super) fn show_phone(self: &Rc<Self>) {
        if self.phone.borrow().is_none()
            && let Err(e) = self.start_phone(false)
        {
            let dialog = adw::AlertDialog::builder().heading(tr("Could not share with the phone")).body(e).close_response("close").build();
            dialog.add_response("close", tr("Close"));
            dialog.present(Some(&self.window));
            return;
        }
        self.phone_dialog();
    }

    fn start_phone(self: &Rc<Self>, renew: bool) -> Result<(), String> {
        let ip = crate::phone::local_ip().ok_or(tr("This computer is not connected to a local network."))?;
        let key = key(renew).map_err(|e| e.to_string())?;
        // The old server lets go of the port before the new one asks for it.
        self.phone.take();
        let (tx, rx) = async_channel::unbounded();
        let root = self.project.borrow().root.clone();
        let server = Server::start(ip, key, root, tx).map_err(|e| e.to_string())?;
        *self.phone.borrow_mut() = Some(server);
        self.phone_btn.set_visible(true);
        self.update_phone();
        self.follow_network();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok(ask) = rx.recv().await {
                let Some(this) = weak.upgrade() else { break };
                this.answer_phone(ask);
            }
        });
        Ok(())
    }

    /// The address changes with the network: keeps sharing on the new one.
    fn follow_network(self: &Rc<Self>) {
        if self.phone_network.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let monitor = gio::NetworkMonitor::default();
        let id = monitor.connect_network_changed(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let shared = this.phone.borrow().as_ref().map(Server::ip);
            let Some(ip) = crate::phone::local_ip().filter(|ip| shared.is_some_and(|s| s != std::net::IpAddr::V4(*ip))) else { return };
            match this.start_phone(false) {
                Ok(()) => this.toast(&trf("The network changed: the phone now needs the address {}", &[&ip])),
                Err(e) => this.toast(&e),
            }
        });
        *self.phone_network.borrow_mut() = Some(id);
    }

    pub(super) fn stop_phone(&self) {
        if let Some(id) = self.phone_network.borrow_mut().take() {
            gio::NetworkMonitor::default().disconnect(id);
        }
        self.phone.take();
        self.phone_edit.set(false);
        self.phone_btn.set_visible(false);
    }

    /// Sends the phone how everything is now (nothing, if it isn't shared).
    pub(super) fn update_phone(&self) {
        let phone = self.phone.borrow();
        let Some(server) = phone.as_ref() else { return };
        let p = self.project.borrow();
        let data = self.data.borrow();
        let text = |f: &Path| f.to_string_lossy().replace('\\', "/");
        let stamp = self.pdf_mtime.get().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
        let status = ["ok", "warning", "error", "busy"].into_iter().find(|c| self.issues_btn.has_css_class(c)).unwrap_or("ok");
        server.update(State {
            name: p.name(),
            spanish: crate::i18n::is_spanish(),
            status,
            text: self.status.label().into(),
            main: text(&p.main),
            files: p.files.iter().map(|f| text(f)).collect(),
            outline: data.index.outline.iter().map(|s| (s.title.clone(), s.level, text(&s.file), s.line)).collect(),
            issues: self.issues.borrow().iter().map(|i| (i.severity == Severity::Error, i.message.clone(), i.file.as_deref().map(text).unwrap_or_default(), i.line.unwrap_or(0))).collect(),
            pdf: (stamp > 0).then(|| p.pdf_path()),
            pdf_stamp: stamp,
            edit: self.phone_edit.get(),
        });
    }

    fn answer_phone(self: &Rc<Self>, ask: Ask) {
        // The switch may have been turned off while the request was on its way.
        let may_edit = self.phone_edit.get();
        match ask {
            Ask::Locate { file, line, reply } => {
                let p = self.project.borrow().clone();
                glib::spawn_future_local(async move {
                    let at = synctex::view(p.root.clone(), p.build_dir.clone(), p.pdf_path(), p.root.join(&file), line).await;
                    let _ = reply.send(at.map(|a| a.page));
                });
            }
            Ask::Save { file, base, text, reply } => {
                // What is written here goes first: the phone then sees whether
                // it was working on an old text.
                self.save();
                let rel = PathBuf::from(&file);
                let abs = self.project.borrow().root.join(&rel);
                let now = fs::read_to_string(&abs);
                // Browsers turn every line ending into \n.
                let text = if now.as_ref().is_ok_and(|n| n.contains("\r\n")) { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text };
                let _ = reply.send(match now {
                    _ if !may_edit || !self.project.borrow().files.contains(&rel) => Saved::Failed,
                    // Also when the phone tries again because it didn't hear back.
                    Ok(now) if now == text => Saved::Ok(text),
                    Ok(now) if crate::phone::hash(&now) != base => Saved::Changed(now),
                    Ok(_) if crate::editor::write_atomic(&abs, text.as_bytes()).is_ok() => {
                        self.editor.reload_external();
                        self.compile();
                        self.refresh_index();
                        Saved::Ok(text)
                    }
                    _ => Saved::Failed,
                });
            }
            Ask::Photo { data, reply } => {
                let added = if may_edit { self.add_photo(&data) } else { None };
                if added.is_some() {
                    self.refresh_files();
                    self.toast(tr("A photo has arrived from the phone"));
                }
                let _ = reply.send(added);
            }
        }
    }

    fn add_photo(&self, data: &[u8]) -> Option<String> {
        let p = self.project.borrow();
        let main = fs::read_to_string(p.root.join(&p.main)).unwrap_or_default();
        let name = glib::DateTime::now_local().ok()?.format("%Y-%m-%d-%H%M%S").ok()?;
        let taken = p.build_dir.join(format!("{}-{name}.jpg", tr("photo")));
        fs::write(&taken, data).ok()?;
        let rel = crate::insert::import_image(&p.root, &main, &taken).ok();
        let _ = fs::remove_file(&taken);
        Some(crate::insert::figure(&rel?, "").0)
    }

    fn phone_dialog(self: &Rc<Self>) {
        let (url, port) = match self.phone.borrow().as_ref() {
            Some(s) => (s.url(), s.port()),
            None => return,
        };
        let code = crate::phone::qr(&url).unwrap_or_default();
        let drawing = gtk::DrawingArea::builder().content_width(216).content_height(216).halign(gtk::Align::Center).css_classes(["qr"]).build();
        drawing.set_draw_func(move |_, cr, w, h| {
            // Black on white in every theme: cameras need it.
            cr.set_source_rgb(1.0, 1.0, 1.0);
            let _ = cr.paint();
            cr.set_source_rgb(0.0, 0.0, 0.0);
            let cell = (f64::from(w.min(h)) / (code.len() as f64 + 6.0)).floor();
            let margin = (f64::from(w) - cell * code.len() as f64) / 2.0;
            for (y, row) in code.iter().enumerate() {
                for (x, _) in row.iter().enumerate().filter(|(_, dark)| **dark) {
                    cr.rectangle(margin + x as f64 * cell, margin + y as f64 * cell, cell, cell);
                }
            }
            let _ = cr.fill();
        });

        let connected = gtk::Label::builder().label(tr("Point the phone's camera at the code")).css_classes(["heading"]).build();
        let address = gtk::Label::builder().label(&url).selectable(true).wrap(true).wrap_mode(gtk::pango::WrapMode::Char).justify(gtk::Justification::Center).max_width_chars(38).css_classes(["caption", "dim-label"]).build();

        let options = adw::PreferencesGroup::new();
        let edit = adw::SwitchRow::builder().title(tr("Edit from the phone")).subtitle(tr("Change the text and add photos taken with it")).active(self.phone_edit.get()).build();
        let weak = Rc::downgrade(self);
        edit.connect_active_notify(move |row| {
            if let Some(this) = weak.upgrade() {
                this.phone_edit.set(row.is_active());
                this.update_phone();
            }
        });
        options.add(&edit);
        if let Some(command) = crate::phone::local_ip().and_then(|ip| firewall_command(ip, port)) {
            let row = adw::ActionRow::builder().title(tr("If it does not load, let it through the firewall")).subtitle(&command).subtitle_selectable(true).build();
            let copy = gtk::Button::builder().icon_name("rx-copy-symbolic").tooltip_text(tr("Copy command")).valign(gtk::Align::Center).css_classes(["flat"]).build();
            let window = self.window.clone();
            copy.connect_clicked(move |_| window.clipboard().set_text(&command));
            row.add_suffix(&copy);
            options.add(&row);
        }
        let note = gtk::Label::builder()
            .label(tr("Both have to be on the same network. It works without the Internet, but the connection is not encrypted: share only on networks you trust."))
            .wrap(true)
            .xalign(0.0)
            .css_classes(["caption", "dim-label"])
            .build();

        let renew = gtk::Button::builder().label(tr("New code")).tooltip_text(tr("The previous one stops working")).hexpand(true).build();
        let stop = gtk::Button::builder().label(tr("Stop sharing")).hexpand(true).css_classes(["destructive-action"]).build();
        let buttons = gtk::Box::builder().spacing(8).homogeneous(true).build();
        buttons.append(&renew);
        buttons.append(&stop);

        let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_start(20).margin_end(20).margin_top(4).margin_bottom(20).build();
        body.append(&drawing);
        body.append(&connected);
        body.append(&address);
        body.append(&options);
        body.append(&note);
        body.append(&buttons);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(&gtk::ScrolledWindow::builder().child(&body).hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).build()));
        let dialog = adw::Dialog::builder().title(tr("On the phone")).content_width(420).child(&view).build();

        let (weak, d) = (Rc::downgrade(self), dialog.downgrade());
        stop.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.stop_phone();
            }
            if let Some(d) = d.upgrade() {
                d.close();
            }
        });
        let (weak, d) = (Rc::downgrade(self), dialog.downgrade());
        renew.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            if let Some(d) = d.upgrade() {
                d.close();
            }
            match this.start_phone(true) {
                Ok(()) => this.phone_dialog(),
                Err(e) => this.toast(&e),
            }
        });
        // Says when the phone has arrived, while the dialog is open.
        let (weak, label, shown) = (Rc::downgrade(self), connected.downgrade(), dialog.downgrade());
        glib::timeout_add_local(Duration::from_millis(700), move || {
            let (Some(this), Some(label)) = (weak.upgrade(), label.upgrade().filter(|l| l.root().is_some())) else { return glib::ControlFlow::Break };
            let phone = this.phone.borrow();
            // The code on screen is for the address of before.
            if phone.as_ref().is_none_or(|s| s.url() != url) {
                if let Some(d) = shown.upgrade() {
                    d.close();
                }
                return glib::ControlFlow::Break;
            }
            if phone.as_ref().is_some_and(Server::connected) {
                label.set_label(tr("The phone is connected"));
            }
            glib::ControlFlow::Continue
        });
        dialog.present(Some(&self.window));
        edit.grab_focus();
    }
}
