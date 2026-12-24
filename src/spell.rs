//! Spell checking (libspelling over enchant/hunspell). The language is taken
//! from the document (babel / polyglossia), so a Spanish thesis is checked in
//! Spanish and an English paper in English, whatever the UI language is.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::project::{has_ext, strip_comment};

/// babel/polyglossia language names → dictionary codes.
const LANGUAGES: &[(&str, &str)] = &[
    ("english", "en_US"),
    ("american", "en_US"),
    ("USenglish", "en_US"),
    ("british", "en_GB"),
    ("UKenglish", "en_GB"),
    ("spanish", "es_ES"),
    ("catalan", "ca_ES"),
    ("galician", "gl_ES"),
    ("basque", "eu_ES"),
    ("french", "fr_FR"),
    ("german", "de_DE"),
    ("ngerman", "de_DE"),
    ("italian", "it_IT"),
    ("portuguese", "pt_PT"),
    ("brazilian", "pt_BR"),
    ("dutch", "nl_NL"),
];

/// Dictionary code for the document's main language, if it declares one.
/// With babel the main language is the last option; polyglossia uses
/// `\setmainlanguage` / `\setdefaultlanguage`.
pub fn document_language(main_src: &str) -> Option<&'static str> {
    let mut found = None;
    for line in main_src.lines().map(strip_comment) {
        for call in crate::index::calls(line) {
            match (call.name, call.arg) {
                ("setmainlanguage" | "setdefaultlanguage", Some(lang)) => {
                    return code_for(lang.trim());
                }
                ("usepackage", Some(pkg)) if pkg.trim() == "babel" => {
                    if let Some(opts) = babel_options(line) {
                        // `main=X` wins; otherwise the last language option is the main one.
                        let main = opts.split(',').find_map(|o| o.trim().strip_prefix("main=").and_then(|l| code_for(l.trim())));
                        found = main.or_else(|| opts.split(',').rev().find_map(|o| code_for(o.trim()))).or(found);
                    }
                }
                ("documentclass", _) => {
                    // \documentclass[spanish]{article} also selects babel's language.
                    if let Some(opts) = bracket(line, "\\documentclass") {
                        found = opts.split(',').rev().find_map(|o| code_for(o.trim())).or(found);
                    }
                }
                _ => {}
            }
        }
    }
    found
}

fn code_for(name: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

/// Options of `\usepackage[...]{babel}` on a line.
fn babel_options(line: &str) -> Option<&str> {
    let at = line.find("{babel}")?;
    let head = &line[..at];
    let open = head.rfind('[')?;
    let close = head.rfind(']')?;
    (close > open).then(|| &head[open + 1..close])
}

fn bracket<'a>(line: &'a str, command: &str) -> Option<&'a str> {
    let rest = &line[line.find(command)? + command.len()..];
    let rest = rest.trim_start().strip_prefix('[')?;
    Some(&rest[..rest.find(']')?])
}

/// Language of a project: the one it declares in any file (the preamble is often
/// apart) or, if it says nothing, the one its text looks like.
pub fn project_language(root: &Path, main: &Path, files: &[PathBuf]) -> Option<&'static str> {
    let read = |f: &Path| std::fs::read_to_string(root.join(f)).ok();
    let tex: Vec<String> = std::iter::once(main).chain(files.iter().map(|f| f.as_path()).filter(|f| *f != main && has_ext(f, "tex"))).take(60).filter_map(read).collect();
    tex.iter().find_map(|src| document_language(src)).or_else(|| guess(&tex))
}

/// Frequent short words that tell these languages apart.
const COMMON: &[(&str, &str)] = &[
    ("en_US", "the of and is that for with are this be by which from we it as not"),
    ("es_ES", "el los las del una es por con para como se al más este esta su lo y"),
    ("fr_FR", "le les des et est une dans pour que qui sur par nous au avec ce sont"),
    ("de_DE", "der die das und ist nicht mit von den ein eine für auf dem sich wird"),
    ("it_IT", "il di che è per della gli nel sono con alla dei delle una questo più"),
    ("pt_PT", "os do da em não uma para com por mais como dos das ao são é"),
    ("ca_ES", "els les amb per és dels una que aquest aquesta més i al són pel"),
];

/// Language of the prose, from its most frequent words. None if it isn't clear.
fn guess(sources: &[String]) -> Option<&'static str> {
    let mut hits = [0usize; COMMON.len()];
    let sets: Vec<HashSet<&str>> = COMMON.iter().map(|(_, words)| words.split(' ').collect()).collect();
    for line in sources.iter().flat_map(|s| s.lines()).map(strip_comment).take(6000) {
        for word in line.split(|c: char| !c.is_alphabetic() && c != '\\').filter(|w| !w.is_empty() && !w.contains('\\')) {
            let word = word.to_lowercase();
            for (n, set) in hits.iter_mut().zip(&sets) {
                *n += usize::from(set.contains(word.as_str()));
            }
        }
    }
    let best = (0..hits.len()).max_by_key(|&i| hits[i])?;
    let second = hits.iter().enumerate().filter(|(i, _)| *i != best).map(|(_, n)| *n).max().unwrap_or(0);
    (hits[best] >= 8 && hits[best] * 10 >= second * 13).then_some(COMMON[best].0)
}

/// Language to use: the user's choice, or the document's, or the UI's.
pub fn resolve(setting: &str, document: Option<&'static str>) -> String {
    if setting != "auto" {
        return setting.to_string();
    }
    document
        .unwrap_or(if crate::i18n::is_spanish() { "es_ES" } else { "en_US" })
        .to_string()
}

/// Readable name for a dictionary code ("en_US" → "English (US)").
pub fn display_name(code: &str) -> String {
    let names = [
        ("en_US", "English (US)"),
        ("en_GB", "English (UK)"),
        ("en", "English"),
        ("es_ES", "Español"),
        ("es", "Español"),
        ("ca_ES", "Català"),
        ("fr_FR", "Français"),
        ("de_DE", "Deutsch"),
        ("it_IT", "Italiano"),
        ("pt_PT", "Português"),
        ("pt_BR", "Português (BR)"),
    ];
    names.iter().find(|(c, _)| *c == code).map_or_else(|| code.to_string(), |(_, n)| n.to_string())
}

/// Names from the TeX world that no dictionary has.
pub const KNOWN: &[&str] = &[
    "rutex", "TeX", "LaTeX", "BibTeX", "biber", "biblatex", "XeTeX", "LuaTeX", "pdfLaTeX", "XeLaTeX", "LuaLaTeX", "TikZ", "PGFPlots", "Beamer", "Overleaf", "arXiv", "DOI", "PDF", "GitHub", "Zotero", "SyncTeX", "Matplotlib", "NumPy", "Python", "Gantt",
];

/// Words in capitals: CIFAR, MNIST, HTTP2.
pub fn acronyms(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().filter(|c| c.is_uppercase()).count() >= 2 && !w.chars().any(char::is_lowercase))
}

/// Uses the closest dictionary that is installed (es_ES → es, en_GB → en_US…).
pub fn installed(checker: &libspelling::Checker, wanted: &str) -> Option<String> {
    let provider = checker.provider();
    let base = wanted.split('_').next().unwrap_or(wanted);
    [wanted.to_string(), base.to_string(), format!("{base}_US"), format!("{base}_ES")]
        .into_iter()
        .find(|code| provider.supports_language(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_document_language() {
        assert_eq!(document_language("\\usepackage[spanish,es-tabla]{babel}"), Some("es_ES"));
        assert_eq!(document_language("\\usepackage[english,spanish]{babel}"), Some("es_ES"));
        assert_eq!(document_language("\\usepackage[main=english,spanish]{babel}"), Some("en_US"));
        assert_eq!(document_language("\\documentclass[12pt,british]{article}\n\\usepackage{babel}"), Some("en_GB"));
        assert_eq!(document_language("\\usepackage{polyglossia}\n\\setmainlanguage{french}"), Some("fr_FR"));
        assert_eq!(document_language("% \\usepackage[spanish]{babel}\n\\usepackage[T1]{fontenc}"), None);
    }

    #[test]
    fn manual_setting_wins() {
        assert_eq!(resolve("en_GB", Some("es_ES")), "en_GB");
        assert_eq!(resolve("auto", Some("es_ES")), "es_ES");
    }

    #[test]
    fn guesses_the_language_of_the_text() {
        let guess = |s: &str| guess(&[s.to_string()]);
        assert_eq!(guess("This document is a tour of the editor and it mixes chapters with figures. We show that the PDF is updated for each of the changes."), Some("en_US"));
        assert_eq!(guess("En este trabajo se estudia el rendimiento de los modelos y se comparan con los resultados del estado del arte para una tarea como esta."), Some("es_ES"));
        assert_eq!(guess("Dans ce travail, nous étudions les modèles et les résultats dans le cadre de la théorie, avec des exemples pour les étudiants."), Some("fr_FR"));
        assert_eq!(guess("\\section{Hi} $x$"), None);
    }

    #[test]
    fn finds_the_language_in_another_file() {
        let dir = std::env::temp_dir().join(format!("rutex-lang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("main.tex"), "\\documentclass{article}\n\\input{preamble}\n").unwrap();
        std::fs::write(dir.join("preamble.tex"), "\\usepackage[spanish]{babel}\n").unwrap();
        let files = ["main.tex", "preamble.tex"].map(PathBuf::from);
        assert_eq!(project_language(&dir, Path::new("main.tex"), &files), Some("es_ES"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finds_acronyms() {
        let found: Vec<&str> = acronyms("On CIFAR-10 and \\textbf{MNIST}, A better HTTP2; ESPAÑA, LaTeX 2026").collect();
        assert_eq!(found, ["CIFAR", "MNIST", "HTTP2", "ESPAÑA"]);
    }
}
