//! What each project looked like when it was closed (open files, cursor,
//! panels, zoom), so opening it again continues where it was left.
//! One small `key=value` file per project in the data folder.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Split,
    Editor,
    Pdf,
}

impl Layout {
    pub fn id(self) -> &'static str {
        match self {
            Layout::Split => "split",
            Layout::Editor => "editor",
            Layout::Pdf => "pdf",
        }
    }

    pub fn parse(s: &str) -> Layout {
        [Layout::Editor, Layout::Pdf].into_iter().find(|l| l.id() == s).unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    /// Open files with their cursor line, in tab order.
    pub files: Vec<(PathBuf, u32)>,
    pub current: Option<PathBuf>,
    pub sidebar: Option<bool>,
    pub page: Option<String>,
    pub layout: Layout,
    /// Share of the width the editor takes.
    pub ratio: Option<f64>,
    pub pdf_zoom: Option<f64>,
    /// Scroll position in the PDF: page and fraction of it.
    pub pdf_at: Option<f64>,
}

fn path_for(root: &Path) -> PathBuf {
    let name = crate::project::build_dir_for(root).file_name().unwrap_or_default().to_os_string();
    gtk::glib::user_data_dir().join("rutex").join("sessions").join(name)
}

impl Session {
    pub fn load(root: &Path) -> Session {
        fs::read_to_string(path_for(root)).map(|t| Session::parse(&t, root)).unwrap_or_default()
    }

    fn parse(text: &str, root: &Path) -> Session {
        let mut s = Session::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            match k {
                "file" => {
                    let (n, f) = v.split_once('\t').unwrap_or(("1", v));
                    if root.join(f).is_file() {
                        s.files.push((f.into(), n.parse().unwrap_or(1)));
                    }
                }
                "current" => s.current = Some(v.into()),
                "sidebar" => s.sidebar = Some(v == "true"),
                "page" => s.page = Some(v.into()),
                "layout" => s.layout = Layout::parse(v),
                "ratio" => s.ratio = v.parse().ok().filter(|r: &f64| (0.15..=0.85).contains(r)),
                "pdf_zoom" => s.pdf_zoom = v.parse().ok().filter(|z: &f64| (0.2..=5.0).contains(z)),
                "pdf_at" => s.pdf_at = v.parse().ok().filter(|z: &f64| *z >= 0.0),
                _ => {}
            }
        }
        s
    }

    fn to_text(&self) -> String {
        let mut out = String::new();
        for (f, n) in &self.files {
            out.push_str(&format!("file={n}\t{}\n", f.display()));
        }
        if let Some(c) = &self.current {
            out.push_str(&format!("current={}\n", c.display()));
        }
        if let Some(v) = self.sidebar {
            out.push_str(&format!("sidebar={v}\n"));
        }
        if let Some(p) = &self.page {
            out.push_str(&format!("page={p}\n"));
        }
        out.push_str(&format!("layout={}\n", self.layout.id()));
        for (k, v) in [("ratio", self.ratio), ("pdf_zoom", self.pdf_zoom), ("pdf_at", self.pdf_at)] {
            if let Some(v) = v {
                out.push_str(&format!("{k}={v:.4}\n"));
            }
        }
        out
    }

    pub fn save(&self, root: &Path) {
        let p = path_for(root);
        let _ = fs::create_dir_all(p.parent().unwrap());
        let _ = fs::write(p, self.to_text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("rutex-session-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.tex"), "").unwrap();
        let s = Session {
            files: vec![("a.tex".into(), 12)],
            current: Some("a.tex".into()),
            sidebar: Some(false),
            page: Some("outline".into()),
            layout: Layout::Editor,
            ratio: Some(0.5),
            pdf_zoom: Some(1.25),
            pdf_at: Some(3.5),
        };
        assert_eq!(Session::parse(&s.to_text(), &dir), s);
        // Files that are gone are skipped.
        assert!(Session::parse("file=3\tgone.tex\n", &dir).files.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
