//! What each menu holds. Few items per menu, grouped by what they act on:
//! the project (left), the build, the view and the application (right).

use super::*;
use crate::ui::Item;

/// Themes as menu rows, each with a small preview of its colors.
pub(super) fn theme_items() -> Vec<Item> {
    crate::theme::choices()
        .into_iter()
        .map(|(id, name, palette)| {
            let icon = match (id.as_str(), &palette) {
                ("system", _) => "rx-system-symbolic",
                ("auto", _) => "rx-palette-symbolic",
                (_, Some(p)) if p.dark => "rx-moon-symbolic",
                _ => "rx-sun-symbolic",
            };
            Item::action(icon, name, "app.theme", &id)
        })
        .collect()
}

pub(super) fn insert_items() -> Vec<Item> {
    vec![
        Item::Cmd("win.insert-image"),
        Item::Cmd("win.insert-table"),
        Item::Cmd("win.insert-csv"),
        Item::Separator,
        Item::Cmd("win.insert-cite"),
        Item::Cmd("win.insert-ref"),
        Item::Cmd("win.insert-link"),
        Item::Separator,
        Item::Cmd("win.equation"),
        Item::Cmd("win.symbols"),
        Item::Separator,
        Item::Cmd("win.add-reference"),
        Item::Cmd("win.zotero-cite"),
    ]
}

pub(super) fn app_items() -> Vec<Item> {
    vec![
        Item::Cmd("win.palette"),
        Item::Cmd("win.find-in-project"),
        Item::Cmd("win.check"),
        Item::Separator,
        Item::Sub { icon: "rx-palette-symbolic", label: tr("Theme").into(), items: theme_items() },
        Item::Cmd("app.spellcheck"),
        Item::Cmd("app.vim"),
        Item::Separator,
        Item::Cmd("app.preferences"),
        Item::Cmd("app.shortcuts"),
        Item::Cmd("app.about"),
    ]
}

pub(super) fn view_items() -> Vec<Item> {
    let layout = |action: &str, name: &'static str| {
        let c = crate::commands::find(action).unwrap();
        Item::Action { icon: c.icon, label: tr(c.label).into(), detail: None, key: crate::commands::key_label(action), action: "win.layout".into(), target: Some(name.to_variant()), danger: false }
    };
    vec![
        layout("win.layout-split", "split"),
        layout("win.layout-editor", "editor"),
        layout("win.layout-pdf", "pdf"),
        Item::Separator,
        Item::Cmd("win.focus-mode"),
        Item::Cmd("win.pdf-fullscreen"),
        Item::Separator,
        Item::Cmd("app.toolbar"),
        Item::Sub { icon: "rx-fold-symbolic", label: tr("Folding").into(), items: ["win.fold", "win.unfold", "win.fold-all", "win.unfold-all"].map(Item::Cmd).into() },
    ]
}

pub(super) fn build_items() -> Vec<Item> {
    vec![
        Item::Cmd("win.compile"),
        Item::Cmd("win.clean"),
        Item::Separator,
        Item::Cmd("app.autocompile"),
        Item::Separator,
        Item::Cmd("win.toggle-issues"),
        Item::Cmd("win.check"),
    ]
}

pub(super) fn recent_items(current: Option<&Path>) -> Vec<Item> {
    config::get()
        .recent
        .iter()
        .filter(|p| Some(p.as_path()) != current)
        .take(8)
        .map(|p| Item::Action {
            icon: "rx-folder-symbolic",
            label: p.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            detail: p.parent().map(tilde),
            key: None,
            action: "app.open-path".into(),
            target: Some(p.to_string_lossy().to_variant()),
            danger: false,
        })
        .collect()
}

impl ProjectWindow {
    pub(super) fn project_items(&self) -> Vec<Item> {
        let mut out = vec![Item::Cmd("win.new-file"), Item::Cmd("app.new-project"), Item::Cmd("win.open")];
        let recent = recent_items(Some(&self.project.borrow().root));
        if !recent.is_empty() {
            out.push(Item::Sub { icon: "rx-clock-symbolic", label: tr("Open recent").into(), items: recent });
        }
        out.extend([
            Item::Separator,
            Item::Cmd("win.history"),
            Item::Cmd("win.save-version"),
        ]);
        if self.sync_btn.is_visible() {
            out.push(Item::Cmd("win.sync"));
        }
        out.extend([
            Item::Separator,
            Item::Sub {
                icon: "rx-export-symbolic",
                label: tr("Export").into(),
                items: ["win.export-pdf", "win.export-docx", "win.export-zip", "win.open-pdf"].map(Item::Cmd).into(),
            },
            Item::Cmd("win.phone"),
            Item::Cmd("win.reveal"),
        ]);
        out
    }
}
