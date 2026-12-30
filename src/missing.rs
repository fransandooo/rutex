//! "File `x.sty' not found": which package provides it. Uses TeX Live's own
//! package database (texlive.tlpdb, installed with TeX Live), so it works
//! offline and without root. On Arch, every TeX Live collection is a pacman
//! package: collection-latexextra → texlive-latexextra.

use std::path::Path;

const TLPDB: &str = "/usr/share/tlpkg/texlive.tlpdb";

/// Missing files mentioned in log messages (`File `x.sty' not found`,
/// `I can't find file `x.tex'`).
pub fn missing_files<'a>(messages: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for msg in messages {
        let Some(start) = msg.find("File `").map(|i| i + 6).or_else(|| msg.find("find file `").map(|i| i + 11)) else { continue };
        let Some(len) = msg[start..].find('\'') else { continue };
        let name = msg[start..start + len].trim();
        if !name.is_empty() && (msg.contains("not found") || msg.contains("can't find")) && !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// Files a failed build needed, from everything TeX and its helpers printed:
/// also fonts, languages and bibliography styles, each with its own message.
pub fn wanted_files(output: &str) -> Vec<String> {
    let mut out = missing_files(output.lines());
    let mut add = |name: String| {
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    };
    let between = |line: &str, before: &str, after: &str| -> Option<String> {
        let rest = &line[line.find(before)? + before.len()..];
        Some(rest[..rest.find(after)?].to_string())
    };
    for line in output.lines() {
        if line.contains("Metric (TFM) file") {
            // "! Font T1/x/m/n/10=xr8t at 10.0pt not loadable: Metric (TFM) file not found"
            if let Some(name) = line.split_once('=').and_then(|(_, r)| r.split_whitespace().next()) {
                add(format!("{name}.tfm"));
            }
        } else if line.contains("babel Error: Unknown option") {
            if let Some(name) = between(line, "option '", "'").or_else(|| between(line, "option `", "'")) {
                add(format!("{name}.ldf"));
            }
        } else if line.contains("I did not find the tikz library") {
            if let Some(name) = between(line, "library '", "'") {
                add(format!("tikzlibrary{name}.code.tex"));
            }
        } else if let Some(name) = line.strip_prefix("I couldn't open style file ") {
            add(name.trim().to_string());
        } else if line.contains("biblatex Error: Style") {
            if let Some(name) = between(line, "Style '", "'").filter(|n| !n.contains('\\')) {
                add(format!("{name}.bbx"));
            }
        } else if line.contains("pdfTeX error") && (line.contains(": Font ") && line.contains("not found") || line.contains("only possible with scalable fonts")) {
            // Without the outlines of the European fonts it tries to draw them,
            // and microtype can't stretch a drawing.
            add("cm-super-t1.map".to_string());
        }
    }
    out
}

/// What the sources load by name: `\\usepackage`, `\\documentclass`, themes.
pub fn loaded_files(source: &str) -> Vec<String> {
    const COMMANDS: &[(&str, &str, &str)] = &[
        ("\\usepackage", "", ".sty"),
        ("\\RequirePackage", "", ".sty"),
        ("\\documentclass", "", ".cls"),
        ("\\usetheme", "beamertheme", ".sty"),
    ];
    let mut out = Vec::new();
    for line in source.lines().map(crate::project::strip_comment) {
        for (command, before, after) in COMMANDS {
            for (i, _) in line.match_indices(command) {
                let mut rest = line[i + command.len()..].trim_start();
                if rest.starts_with('[') {
                    let Some(end) = rest.find(']') else { continue };
                    rest = rest[end + 1..].trim_start();
                }
                let Some(names) = rest.strip_prefix('{').and_then(|r| r.split_once('}')) else { continue };
                for name in names.0.split(',').map(str::trim).filter(|n| !n.is_empty() && !n.contains(['\\', '#', '/'])) {
                    let file = format!("{before}{name}{after}");
                    if !out.contains(&file) {
                        out.push(file);
                    }
                }
            }
        }
    }
    out
}

#[derive(Debug, PartialEq, Eq)]
pub struct Provider {
    /// TeX Live package (e.g. "simplekv").
    pub package: String,
    /// TeX Live collection that includes it (e.g. "collection-plaingeneric").
    pub collection: Option<String>,
}

impl Provider {
    /// Arch package that installs it ("texlive-plaingeneric").
    pub fn arch_package(&self) -> Option<String> {
        self.collection.as_deref()?.strip_prefix("collection-").map(|c| format!("texlive-{c}"))
    }
}

/// Finds the TeX Live package shipping `file` (by file name), or None if no
/// package has it (usually a typo in \usepackage).
pub fn lookup(file: &str) -> Option<Provider> {
    let db = std::fs::read_to_string(TLPDB).ok()?;
    lookup_in(&db, file)
}

pub fn available() -> bool {
    Path::new(TLPDB).is_file()
}

/// Whether a path of the database is that file, for TeX to read: many packages
/// have an example called `main.tex` in their documentation.
pub fn is_it(path: &str, file: &str) -> bool {
    path.strip_suffix(file).is_some_and(|dir| dir.ends_with('/')) && !path.contains("/doc/") && !path.contains("/source/")
}

pub fn lookup_in(db: &str, file: &str) -> Option<Provider> {
    // Without an extension TeX tries .tex.
    let wanted = if file.contains('.') { file.to_string() } else { format!("{file}.tex") };
    let mut current = "";
    let mut package = None;
    for line in db.lines() {
        if let Some(name) = line.strip_prefix("name ") {
            current = name;
        } else if line.starts_with(' ') && line.split_whitespace().next().is_some_and(|f| is_it(f, &wanted)) {
            // Packages named like "foo.x86_64-linux" hold binaries; skip them.
            if !current.contains('.') {
                package = Some(current.to_string());
                break;
            }
        }
    }
    let package = package?;
    let depend = format!("depend {package}");
    let mut collection = None;
    for line in db.lines() {
        if let Some(name) = line.strip_prefix("name ") {
            current = name;
        } else if line == depend && current.starts_with("collection-") {
            collection = Some(current.to_string());
            break;
        }
    }
    Some(Provider { package, collection })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_missing_files_in_log() {
        let msgs = [
            "LaTeX Error: File `noexiste.sty' not found. — \\usepackage",
            "! I can't find file `simplekv.tex'.",
            "LaTeX Warning: Reference `x' undefined",
        ];
        assert_eq!(missing_files(msgs), ["noexiste.sty", "simplekv.tex"]);
    }

    #[test]
    fn finds_what_a_build_needed() {
        let out = "! LaTeX Error: File `a.sty' not found.\n\
            ./main.tex:3: Package babel Error: Unknown option 'french'.\n\
            ! Font T1/x/m/n/10=pplr8t at 10.0pt not loadable: Metric (TFM) file not found.\n\
            ! Package tikz Error: I did not find the tikz library 'cd'. I looked for files\n\
            biblatex.sty:16481: Package biblatex Error: Style 'apa' not found.\n\
            ...rrmessage Package biblatex Error: Style '\\blx@bbxfile ' not found.\n\
            I couldn't open style file IEEEtran.bst\n\
            !pdfTeX error: pdflatex (file ecrm1000): Font ecrm1000 at 600 not found\n";
        assert_eq!(wanted_files("!pdfTeX error: pdflatex (font expansion): auto expansion is only possible with scalable fonts.\n"), ["cm-super-t1.map"]);
        assert_eq!(wanted_files(out), ["a.sty", "french.ldf", "pplr8t.tfm", "tikzlibrarycd.code.tex", "apa.bbx", "IEEEtran.bst", "cm-super-t1.map"]);
        let src = "\\documentclass[a4paper]{memoir}\n\\usepackage{a, b}\\usepackage[x=1]{c} % \\usepackage{no}\n\\usetheme{metropolis}\n\\newcommand{\\x}[1]{\\usepackage{#1}}";
        assert_eq!(loaded_files(src), ["memoir.cls", "a.sty", "b.sty", "c.sty", "beamerthememetropolis.sty"]);
    }

    #[test]
    fn looks_up_packages() {
        let db = "name collection-plaingeneric\ndepend simplekv\n\nname simplekv\nrunfiles size=3\n texmf-dist/tex/generic/simplekv/simplekv.tex\n\nname foo.x86_64-linux\nbinfiles\n bin/x86_64-linux/simplekv.tex\n";
        let p = lookup_in(db, "simplekv.tex").unwrap();
        assert_eq!(p, Provider { package: "simplekv".into(), collection: Some("collection-plaingeneric".into()) });
        assert_eq!(p.arch_package().as_deref(), Some("texlive-plaingeneric"));
        assert_eq!(lookup_in(db, "nothere.sty"), None);
        assert_eq!(lookup_in("name x\ndocfiles\n texmf-dist/doc/latex/x/main.tex\n", "main.tex"), None);
    }

    /// Against the real database, when TeX Live is installed.
    #[test]
    fn real_tlpdb() {
        if !available() {
            return;
        }
        let p = lookup("fontawesome5.sty").unwrap();
        assert_eq!(p.arch_package().as_deref(), Some("texlive-fontsextra"));
        assert!(lookup("definitely-not-a-package-xyz.sty").is_none());
    }
}
