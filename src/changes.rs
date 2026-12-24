//! A PDF with what changed since a version: new text in blue, deleted text in
//! red. latexdiff (it comes with TeX Live) compares the two sources and the
//! result is built like the document itself, in a folder of its own.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use crate::compiler::{self, Engine};
use crate::history::History;
use crate::i18n::tr;
use crate::project::Project;

/// Builds it (blocking, it can take as long as a clean build).
pub fn build(project: &Project, history: &History, id: &str) -> Result<PathBuf, String> {
    // What was here belongs to another comparison.
    let all = project.build_dir.join("changes");
    let _ = fs::remove_dir_all(&all);
    let dir = all.join(id.get(..12).unwrap_or(id));
    let old = dir.join("old");
    let fail = |e: std::io::Error| e.to_string();
    fs::create_dir_all(&old).map_err(fail)?;

    // The sources as they were. Images are taken from the project of now.
    for rel in history.files_at(id).into_iter().filter(|f| ["tex", "ltx", "tikz", "sty", "cls"].iter().any(|e| crate::project::has_ext(f, e))) {
        let Some(text) = history.file_at(id, &rel) else { continue };
        let to = old.join(&rel);
        fs::create_dir_all(to.parent().unwrap_or(&old)).map_err(fail)?;
        fs::write(to, text).map_err(fail)?;
    }
    let before = old.join(&project.main);
    if !before.is_file() {
        return Err(tr("The main file did not exist in that version.").into());
    }

    // Underlined and struck through needs ulem, which small TeX installations
    // don't have. Without it, the colors and a smaller size for what is gone.
    let mut find = compiler::command("kpsewhich");
    find.arg("ulem.sty");
    let ulem = compiler::run(find, Duration::from_secs(10)).is_ok_and(|o| o.status.success());

    let mut cmd = compiler::command("latexdiff");
    cmd.current_dir(&project.root).args(["--flatten", "--encoding=utf8", "--math-markup=coarse", "--graphics-markup=none", if ulem { "--type=UNDERLINE" } else { "--type=CFONT" }, "--append-context2cmd=abstract"]);
    cmd.arg(&before).arg(project.root.join(&project.main));
    let out = compiler::run(cmd, Duration::from_secs(60)).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => tr("latexdiff was not found. It is part of TeX Live (package texlive-binextra on Arch, texlive-extra-utils on Debian and Ubuntu).").to_string(),
        _ => e.to_string(),
    })?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(String::from_utf8_lossy(&out.stderr).lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
    }
    let source = dir.join("changes.tex");
    fs::write(&source, &out.stdout).map_err(fail)?;

    // Like the main build: same engine, same folder for its relative paths.
    for f in project.files.iter().filter_map(|f| f.parent()) {
        let _ = fs::create_dir_all(dir.join(f));
    }
    let main_src = fs::read_to_string(project.root.join(&project.main)).unwrap_or_default();
    let mut cmd = compiler::command("latexmk");
    cmd.current_dir(&project.root).args(["-interaction=nonstopmode", "-f"]).arg(format!("-outdir={}", dir.display()));
    if let Some(flag) = Engine::detect(&project.root, &main_src).flag() {
        cmd.arg(flag);
    }
    cmd.arg(&source);
    let out = compiler::run(cmd, Duration::from_secs(240)).map_err(fail)?;
    let pdf = dir.join("changes.pdf");
    if pdf.is_file() {
        return Ok(pdf);
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let why: Vec<&str> = text.lines().filter(|l| l.starts_with('!')).take(4).collect();
    Err(format!("{}\n\n{}", tr("LaTeX could not build the comparison."), why.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs git and TeX Live. Run with `cargo test -- --ignored changes`.
    #[test]
    #[ignore]
    fn builds_a_pdf_with_the_changes() {
        let dir = std::env::temp_dir().join(format!("rutex-changes-{}", std::process::id()));
        let root = dir.join("doc");
        fs::create_dir_all(root.join("parts")).unwrap();
        fs::write(root.join("main.tex"), "\\documentclass{article}\n\\begin{document}\n\\input{parts/one}\n\\end{document}\n").unwrap();
        fs::write(root.join("parts/one.tex"), "The quick brown fox.\n").unwrap();
        let project = Project { root: root.clone(), main: "main.tex".into(), files: vec!["main.tex".into(), "parts/one.tex".into()], build_dir: dir.join("build") };
        let history = History::in_folder(&dir.join("history"), &root);
        history.snapshot(Some("first")).unwrap();
        fs::write(root.join("parts/one.tex"), "The slow brown fox.\n").unwrap();
        let id = history.versions(1)[0].id.clone();
        let pdf = build(&project, &history, &id).unwrap();
        assert!(pdf.is_file());
        let tex = fs::read_to_string(pdf.with_extension("tex")).unwrap();
        assert!(tex.contains("\\DIFdelbegin \\DIFdel{quick") && tex.contains("\\DIFaddbegin \\DIFadd{slow"), "{tex}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
