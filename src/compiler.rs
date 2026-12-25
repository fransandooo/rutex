//! Running latexmk (and any other external program) without leaving orphans:
//! - each child has its own process group, so killing it also kills the
//!   pdflatex/biber that latexmk launches (on Windows, its process tree);
//! - on Linux, `PR_SET_PDEATHSIG` makes the kernel kill the child if rutex dies
//!   suddenly. It fires when the *thread* that forked dies, so builds are always
//!   started from the main thread, which lives as long as the program;
//! - a global list allows killing everything on exit.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use gtk::gio;

use crate::logparse::{self, Issue};
use crate::project::{self, Project};

static RUNNING: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// A `Command` that dies with us and leads its own process group.
#[cfg(unix)]
pub fn command(program: &str) -> Command {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null()).process_group(0);
    if let Some(path) = crate::tex::path() {
        cmd.env("PATH", path);
    }
    #[cfg(target_os = "linux")]
    {
        let parent = std::process::id() as i32;
        // SAFETY: only async-signal-safe calls between fork and exec.
        unsafe {
            cmd.pre_exec(move || {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                // The parent may have died between the fork and the prctl.
                if libc::getppid() != parent {
                    libc::_exit(1);
                }
                Ok(())
            });
        }
    }
    cmd
}

#[cfg(windows)]
pub fn command(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
    if let Some(path) = crate::tex::path() {
        cmd.env("PATH", path);
    }
    cmd
}

/// Kills a program and everything it launched.
#[cfg(unix)]
pub fn kill(pid: i32) {
    // SAFETY: plain system call; a group that is gone only returns an error.
    unsafe {
        libc::kill(-pid, libc::SIGKILL);
    }
}

#[cfg(windows)]
pub fn kill(pid: i32) {
    let _ = command("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// Runs a program to its end (blocking), or kills it when it takes too long.
pub fn run(mut cmd: Command, limit: Duration) -> io::Result<Output> {
    let child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let pid = child.id() as i32;
    RUNNING.lock().unwrap().push(pid);
    let (done, finished) = std::sync::mpsc::channel::<()>();
    let watch = std::thread::spawn(move || {
        if finished.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            kill(pid);
        }
    });
    let out = child.wait_with_output();
    drop(done);
    let _ = watch.join();
    RUNNING.lock().unwrap().retain(|p| *p != pid);
    out
}

/// For a program that is not waited for with `run`: so that `kill_all` knows it.
pub fn track(pid: i32) {
    RUNNING.lock().unwrap().push(pid);
}

pub fn untrack(pid: i32) {
    RUNNING.lock().unwrap().retain(|p| *p != pid);
}

pub fn kill_all() {
    let pids = std::mem::take(&mut *RUNNING.lock().unwrap());
    for pid in pids {
        kill(pid);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    PdfLatex,
    XeLatex,
    LuaLatex,
    /// Hay un latexmkrc en el proyecto y ningún comentario mágico: que decida él.
    FromRc,
}

impl Engine {
    pub fn detect(root: &Path, main_src: &str) -> Engine {
        if let Some(p) = project::magic_comment(main_src, "program") {
            let p = p.to_ascii_lowercase();
            if p.contains("xelatex") {
                return Engine::XeLatex;
            } else if p.contains("lualatex") {
                return Engine::LuaLatex;
            } else if p.contains("pdflatex") {
                return Engine::PdfLatex;
            }
        }
        if root.join("latexmkrc").exists() || root.join(".latexmkrc").exists() {
            return Engine::FromRc;
        }
        let needs_unicode_engine = main_src.lines().map(project::strip_comment).any(|l| {
            l.contains("{fontspec}") || l.contains("{unicode-math}") || l.contains("{polyglossia}")
        });
        if needs_unicode_engine { Engine::XeLatex } else { Engine::PdfLatex }
    }

    pub fn flag(self) -> Option<&'static str> {
        match self {
            Engine::PdfLatex => Some("-pdf"),
            Engine::XeLatex => Some("-pdfxe"),
            Engine::LuaLatex => Some("-pdflua"),
            Engine::FromRc => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Engine::PdfLatex => "pdfLaTeX",
            Engine::XeLatex => "XeLaTeX",
            Engine::LuaLatex => "LuaLaTeX",
            Engine::FromRc => "latexmkrc",
        }
    }
}

pub struct Outcome {
    pub ok: bool,
    pub issues: Vec<Issue>,
    /// Salida de latexmk (para cuando falla antes de llegar a TeX).
    pub output: String,
    pub pdf: Option<(PathBuf, SystemTime)>,
    pub elapsed: Duration,
}

pub struct Running {
    pub pid: i32,
    pub engine: Engine,
    child: Child,
    started: Instant,
    pdf: PathBuf,
    log: PathBuf,
}

pub fn spawn(project: &Project, force: bool) -> io::Result<Running> {
    let main_src = fs::read_to_string(project.root.join(&project.main)).unwrap_or_default();
    let engine = Engine::detect(&project.root, &main_src);

    fs::create_dir_all(&project.build_dir)?;
    // TeX no crea subcarpetas: replicamos las del proyecto para los .aux de \include.
    for f in &project.files {
        if let Some(parent) = f.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = fs::create_dir_all(project.build_dir.join(parent));
        }
    }

    let mut cmd = command("latexmk");
    cmd.current_dir(&project.root)
        .env("max_print_line", "10000")
        .env("error_line", "254")
        .env("half_error_line", "238")
        .arg("-interaction=nonstopmode")
        .arg("-file-line-error")
        .arg("-synctex=1")
        .arg("-f")
        .arg(format!("-outdir={}", project.build_dir.display()));
    if force {
        cmd.arg("-g");
    }
    if let Some(flag) = engine.flag() {
        cmd.arg(flag);
    }
    cmd.arg(&project.main).stdout(Stdio::piped()).stderr(Stdio::piped());

    let child = cmd.spawn()?;
    let pid = child.id() as i32;
    RUNNING.lock().unwrap().push(pid);
    Ok(Running { pid, engine, child, started: Instant::now(), pdf: project.pdf_path(), log: project.log_path() })
}

impl Running {
    /// Espera en un hilo del pool de GIO y parsea el log allí mismo.
    pub async fn wait(self) -> Outcome {
        let Running { pid, child, started, pdf, log, .. } = self;
        let result = gio::spawn_blocking(move || {
            let out = child.wait_with_output();
            let issues = fs::read(&log).map(|b| logparse::parse(&String::from_utf8_lossy(&b))).unwrap_or_default();
            (out, issues)
        })
        .await;
        RUNNING.lock().unwrap().retain(|p| *p != pid);

        let (out, issues) = match result {
            Ok(r) => r,
            Err(_) => (Err(io::Error::other(crate::i18n::tr("the build thread failed"))), Vec::new()),
        };
        let (ok, output) = match out {
            Ok(o) => {
                let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
                text.push_str(&String::from_utf8_lossy(&o.stderr));
                (o.status.success(), tail(&text, 300))
            }
            Err(e) => (false, e.to_string()),
        };
        let pdf = fs::metadata(&pdf).and_then(|m| m.modified()).ok().map(|t| (pdf, t));
        Outcome { ok, issues, output, pdf, elapsed: started.elapsed() }
    }
}

/// Palabras del documento entero (siguiendo \\input/\\include) con texcount.
pub async fn word_count(root: PathBuf, main: PathBuf) -> Option<WordCount> {
    gio::spawn_blocking(move || {
        let out = command("texcount").current_dir(&root).args(["-inc", "-sum", "-brief", "-utf8"]).arg(&main).output().ok()?;
        parse_word_count(&String::from_utf8_lossy(&out.stdout))
    })
    .await
    .ok()
    .flatten()
}

/// Words of the whole document and of each file, in document order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WordCount {
    pub total: u64,
    pub files: Vec<(String, u64)>,
}

/// Parses `texcount -inc -sum -brief`: "274: Included file: ./chapters/intro.tex".
pub fn parse_word_count(text: &str) -> Option<WordCount> {
    let mut wc = WordCount::default();
    let mut total = None;
    for line in text.lines() {
        let Some((n, rest)) = line.split_once(':') else { continue };
        let Ok(n) = n.trim().parse::<u64>() else { continue };
        let rest = rest.trim();
        if rest.starts_with("File(s) total") {
            total = Some(n);
        } else if let Some(f) = rest.strip_prefix("Included file:").or_else(|| rest.strip_prefix("File:")) {
            wc.files.push((f.trim().trim_start_matches("./").to_string(), n));
        }
    }
    wc.total = total.or_else(|| Some(wc.files.iter().map(|f| f.1).sum()))?;
    Some(wc)
}

fn tail(text: &str, max_lines: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(max_lines)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_texcount() {
        let out = "60: File: main.tex\n274: Included file: ./chapters/introduction.tex\nSum of files: main.tex\n877: File(s) total: main.tex\n";
        let wc = parse_word_count(out).unwrap();
        assert_eq!(wc.total, 877);
        assert_eq!(wc.files, vec![("main.tex".to_string(), 60), ("chapters/introduction.tex".to_string(), 274)]);
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_hangs_is_killed() {
        let start = Instant::now();
        let mut cmd = command("sleep");
        cmd.arg("30");
        assert!(!run(cmd, Duration::from_millis(200)).unwrap().status.success());
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(run(command("true"), Duration::from_secs(10)).unwrap().status.success());
    }

    #[test]
    fn engine_detection() {
        let root = Path::new("/nonexistent");
        assert_eq!(Engine::detect(root, "\\documentclass{article}"), Engine::PdfLatex);
        assert_eq!(Engine::detect(root, "\\usepackage{fontspec}"), Engine::XeLatex);
        assert_eq!(Engine::detect(root, "% \\usepackage{fontspec}"), Engine::PdfLatex);
        assert_eq!(Engine::detect(root, "% !TEX program = lualatex\n\\usepackage{fontspec}"), Engine::LuaLatex);
    }
}
