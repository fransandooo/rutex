//! LaTeX for whoever doesn't have it. When the system has no TeX, rutex installs
//! TinyTeX (TeX Live, only smaller) in a folder of its own: no administrator,
//! nothing outside that folder. Packages a document needs and are not there are
//! added when a build misses them. A TeX of the system always goes first.
//!
//! Downloading and unpacking are left to `curl` and `tar`, which every system
//! has, Windows 10 included.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, RwLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gtk::glib;

use crate::compiler;
use crate::i18n::{tr, trf};

const RELEASES: &str = "https://github.com/rstudio/tinytex-releases/releases";

/// What the templates, the example and rutex itself use and TinyTeX lacks.
const EXTRA: &[&str] = &[
    "synctex", "latexdiff", "babel-spanish", "hyphen-spanish", "pgfplots", "circuitikz", "forest", "pgfgantt", "tikz-cd", "listingsutf8", "cm-super", "beamertheme-metropolis", "ieeetran",
];

/// Written when everything went well: without it the folder is half made.
const READY: &str = "rutex-ready";

/// Written when trying to add what was left out: its date says when.
const REPAIR: &str = "rutex-repair";

/// Programs of our own TeX, when it is the one in use.
static OWN: RwLock<Option<PathBuf>> = RwLock::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);
/// Packages are installed one thing at a time: two `tlmgr` would step on each other.
static PACKAGES: Mutex<()> = Mutex::new(());

/// Where our TeX goes. TeX is not fond of spaces or accents in its own path.
pub fn home() -> PathBuf {
    if cfg!(target_os = "macos") {
        glib::home_dir().join("Library/rutex/tex")
    } else if cfg!(windows) {
        let dir = glib::user_data_dir().join("rutex").join("tex");
        let plain = dir.to_str().is_some_and(|s| s.is_ascii() && !s.contains(' '));
        if plain { dir } else { std::env::var_os("ProgramData").map_or(PathBuf::from("C:\\ProgramData"), PathBuf::from).join("rutex").join("tex") }
    } else {
        glib::user_data_dir().join("rutex/tex")
    }
}

/// The folder with the programs: `bin/x86_64-linux`, `bin/windows`…
fn programs(home: &Path) -> Option<PathBuf> {
    fs::read_dir(home.join("bin")).ok()?.flatten().map(|e| e.path()).find(|p| p.is_dir())
}

/// Whether the system has a TeX rutex can use.
fn in_system() -> bool {
    let Some(latexmk) = glib::find_program_in_path("latexmk") else { return false };
    // MiKTeX has latexmk but not the Perl it is written in.
    !cfg!(windows) || !latexmk.to_string_lossy().to_lowercase().contains("miktex") || glib::find_program_in_path("perl").is_some()
}

/// Looks for a TeX again. At startup and after installing or removing ours.
pub fn detect() {
    let home = home();
    let own = (!in_system() && home.join(READY).is_file()).then(|| programs(&home)).flatten();
    *OWN.write().unwrap() = own;
}

pub fn is_own() -> bool {
    OWN.read().unwrap().is_some()
}

pub fn available() -> bool {
    is_own() || in_system()
}

/// PATH for the programs rutex runs, with our TeX first if it is in use.
pub fn path() -> Option<OsString> {
    path_with(OWN.read().unwrap().as_deref()?)
}

fn path_with(bin: &Path) -> Option<OsString> {
    let rest = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&rest))).ok()
}

/// "TeX Live 2026", from the installation itself.
pub fn version() -> Option<String> {
    let text = fs::read_to_string(home().join("release-texlive.txt")).ok()?;
    Some(format!("TeX Live {}", year_in(&text)?))
}

fn year_in(text: &str) -> Option<&str> {
    text.split_whitespace().find(|w| w.len() == 4 && w.bytes().all(|b| b.is_ascii_digit()))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Bytes so far, and of how many.
    Download(u64, u64),
    Unpack,
    Packages,
}

pub fn cancel() {
    CANCEL.store(true, Ordering::Relaxed);
}

fn cancelled() -> bool {
    CANCEL.load(Ordering::Relaxed)
}

/// Downloads and installs TeX (blocking). `Ok(false)`: it was cancelled.
pub fn install(progress: impl Fn(Step)) -> Result<bool, String> {
    CANCEL.store(false, Ordering::Relaxed);
    let home = home();
    // Nothing should use the one there is while it is being replaced.
    *OWN.write().unwrap() = None;
    match install_in(&home, &progress) {
        Ok(()) => {
            detect();
            Ok(true)
        }
        Err(e) => {
            detect();
            if cancelled() { Ok(false) } else { Err(e) }
        }
    }
}

fn install_in(home: &Path, progress: &impl Fn(Step)) -> Result<(), String> {
    let io = |e: io::Error| e.to_string();
    let parent = home.parent().ok_or("no folder")?;
    fs::create_dir_all(parent).map_err(io)?;

    // The address of the latest version ends in its name.
    let offline = || tr("Could not download LaTeX. Check your connection and try again.").to_string();
    let mut ask = compiler::command("curl");
    ask.args(["-sfIL", "--connect-timeout", "20", "-w", "\n%{url_effective}"]).arg(format!("{RELEASES}/latest"));
    let out = compiler::run(ask, Duration::from_secs(60)).map_err(|e| if e.kind() == io::ErrorKind::NotFound { tr("The program “curl” is needed to download LaTeX.").to_string() } else { e.to_string() })?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let version = text.lines().last().and_then(|l| l.trim().rsplit_once("/tag/")).map(|(_, v)| v.to_string()).filter(|_| out.status.success()).ok_or_else(offline)?;
    let name = asset(&version).ok_or_else(|| tr("There is no LaTeX to download for this kind of processor.").to_string())?;
    let url = format!("{RELEASES}/download/{version}/{name}");

    let file = parent.join(&name);
    if !file.is_file() {
        download(&url, &file, &CANCEL, &|n, total| progress(Step::Download(n, total))).map_err(|e| if e.is_empty() { offline() } else { e })?;
    }
    if cancelled() {
        return Err(String::new());
    }

    progress(Step::Unpack);
    let _ = fs::remove_dir_all(home);
    fs::create_dir_all(home).map_err(io)?;
    if let Err(e) = unpack(&file, home) {
        // A damaged download would fail again and again.
        let _ = fs::remove_file(&file);
        return Err(e);
    }
    if cancelled() {
        return Err(String::new());
    }

    progress(Step::Packages);
    let bin = programs(home).ok_or_else(|| tr("The LaTeX that was downloaded is not complete. Try again.").to_string())?;
    add(home, &bin, EXTRA)?;
    try_it(home, &bin)?;
    fs::write(home.join(READY), &version).map_err(io)?;
    let _ = fs::remove_file(&file);
    Ok(())
}

/// The file for this computer in a TinyTeX release.
fn asset(version: &str) -> Option<String> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", _) => format!("TinyTeX-windows-{version}.exe"),
        ("macos", _) => format!("TinyTeX-darwin-{version}.tar.xz"),
        ("linux", "x86_64") => format!("TinyTeX-linux-x86_64-{version}.tar.xz"),
        ("linux", "aarch64") => format!("TinyTeX-linux-arm64-{version}.tar.xz"),
        _ => return None,
    })
}

/// Downloads to a file next to the final one, going on from where it stopped.
/// An empty error: it was the network, or `stop`.
pub fn download(url: &str, to: &Path, stop: &AtomicBool, progress: &impl Fn(u64, u64)) -> Result<(), String> {
    let mut ask = compiler::command("curl");
    ask.args(SAFE).args(["-sfIL", "--connect-timeout", "20", url]);
    let head = compiler::run(ask, Duration::from_secs(60)).map_err(|e| e.to_string())?;
    let total = content_length(&String::from_utf8_lossy(&head.stdout)).ok_or("")?;

    let part = to.with_extension("part");
    let size = || fs::metadata(&part).map_or(0, |m| m.len());
    progress(size(), total);
    if size() != total {
        let mut cmd = compiler::command("curl");
        cmd.args(SAFE).args(["-sfL", "--retry", "3", "--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "60", "-C", "-", "-o"]).arg(&part).arg(url);
        let mut child = cmd.stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let pid = child.id() as i32;
        compiler::track(pid);
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                compiler::untrack(pid);
                if !status.success() {
                    return Err(String::new());
                }
                break;
            }
            if stop.load(Ordering::Relaxed) {
                compiler::untrack(pid);
                compiler::kill(pid);
                let _ = child.wait();
                return Err(String::new());
            }
            progress(size(), total);
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    if size() != total {
        let _ = fs::remove_file(&part);
        return Err(String::new());
    }
    fs::rename(&part, to).map_err(|e| e.to_string())
}

/// Never anything but HTTPS, wherever the address leads.
pub const SAFE: [&str; 4] = ["--proto", "=https,file", "--proto-redir", "=https"];

/// The last one: the others are of the addresses that lead to it.
fn content_length(headers: &str) -> Option<u64> {
    headers.lines().filter_map(|l| l.split_once(':')).filter(|(k, _)| k.eq_ignore_ascii_case("content-length")).filter_map(|(_, v)| v.trim().parse().ok()).rfind(|n| *n > 0)
}

fn unpack(file: &Path, home: &Path) -> Result<(), String> {
    let cmd = if cfg!(windows) {
        // It unpacks itself, into a folder called TinyTeX.
        // `command`, so that it doesn't open a terminal.
        let mut cmd = compiler::command(&file.to_string_lossy());
        let mut to = OsString::from("-o");
        to.push(home);
        cmd.arg("-y").arg(to);
        cmd
    } else {
        let mut cmd = compiler::command("tar");
        cmd.arg("-xf").arg(file).arg("-C").arg(home).args(["--strip-components", "1"]);
        cmd
    };
    let out = compiler::run(cmd, Duration::from_secs(900)).map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(trf("Could not unpack LaTeX: {}", &[&last_lines(&out)]));
    }
    if cfg!(windows) {
        let inner = fs::read_dir(home).ok().and_then(|d| d.flatten().map(|e| e.path()).find(|p| p.join("bin").is_dir()));
        if let Some(inner) = inner {
            for entry in fs::read_dir(&inner).map_err(|e| e.to_string())?.flatten() {
                fs::rename(entry.path(), home.join(entry.file_name())).map_err(|e| e.to_string())?;
            }
            let _ = fs::remove_dir(&inner);
        }
    }
    Ok(())
}

/// A program of our TeX, also before it is the one in use.
fn own_command(bin: &Path, program: &str) -> Command {
    // On Windows tlmgr is a script, which is not found by its name alone.
    let script = bin.join(format!("{program}.bat"));
    let mut cmd = if cfg!(windows) && script.is_file() { compiler::command(&script.to_string_lossy()) } else { compiler::command(program) };
    if let Some(path) = path_with(bin) {
        cmd.env("PATH", path);
    }
    cmd
}

/// Compiles two words: better to know now than in the middle of a document.
fn try_it(home: &Path, bin: &Path) -> Result<(), String> {
    let dir = home.join("rutex-try");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("try.tex"), "\\documentclass{article}\\begin{document}It works.\\end{document}\n").map_err(|e| e.to_string())?;
    let mut cmd = own_command(bin, "latexmk");
    cmd.current_dir(&dir).args(["-pdf", "-interaction=nonstopmode", "try.tex"]);
    let out = compiler::run(cmd, Duration::from_secs(300)).map_err(|e| e.to_string())?;
    let ok = out.status.success() && dir.join("try.pdf").is_file();
    let _ = fs::remove_dir_all(&dir);
    if ok { Ok(()) } else { Err(trf("LaTeX was installed but does not work: {}", &[&last_lines(&out)])) }
}

fn last_lines(out: &Output) -> String {
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(4)..].join("\n")
}

/// `tlmgr` with its arguments. On Windows `tlmgr.bat` ends with 0 even when
/// tlmgr failed, so its Perl script is run without it. Only updating tlmgr
/// itself needs the .bat, which is what replaces the files in use.
fn tlmgr_command(home: &Path, bin: &Path, args: &[&str]) -> Command {
    let tlperl = home.join("tlpkg").join("tlperl");
    let perl = tlperl.join("bin").join("perl.exe");
    let mut cmd = if cfg!(windows) && !args.contains(&"--self") && perl.is_file() {
        let mut cmd = own_command(bin, &perl.to_string_lossy());
        cmd.env("PERL5LIB", tlperl.join("lib"));
        cmd.arg(home.join("texmf-dist").join("scripts").join("texlive").join("tlmgr.pl"));
        cmd
    } else {
        own_command(bin, "tlmgr")
    };
    cmd.args(args);
    cmd
}

/// Runs `tlmgr`, sorting out the two things that stop it: that it has to be
/// updated first, and that TeX Live has moved on to the next year, when what
/// goes with ours is only in the archive.
fn tlmgr(home: &Path, bin: &Path, args: &[&str]) -> Result<String, String> {
    let run = |args: &[&str]| -> Result<(bool, String, Output), String> {
        let out = compiler::run(tlmgr_command(home, bin, args), Duration::from_secs(900)).map_err(|e| e.to_string())?;
        let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        Ok((out.status.success(), text, out))
    };
    let (mut ok, mut text, mut out) = run(args)?;
    if !ok && text.contains("is older than remote repository") {
        let release = fs::read_to_string(home.join("release-texlive.txt")).unwrap_or_default();
        let year = year_in(&release).ok_or("no year")?;
        run(&["option", "repository", &format!("https://ftp.math.utah.edu/pub/tex/historic/systems/texlive/{year}/tlnet-final")])?;
        (ok, text, out) = run(args)?;
    }
    if !ok && text.contains("update --self") {
        run(&["update", "--self"])?;
        (ok, text, out) = run(args)?;
    }
    if ok { Ok(text) } else { Err(last_lines(&out)) }
}

fn add(home: &Path, bin: &Path, packages: &[&str]) -> Result<(), String> {
    let mut args = vec!["install"];
    args.extend(packages);
    tlmgr(home, bin, &args).map(drop).map_err(|e| trf("Could not install LaTeX packages: {}", &[&e]))
}

/// Packages of `EXTRA` that our TeX lacks: rutex 0.3.0 could leave them out on
/// Windows. It only looks at which files there are. None if they were already
/// asked for today: without a connection, or one that TeX Live no longer has.
pub fn lacking() -> Vec<&'static str> {
    let home = home();
    let today = fs::metadata(home.join(REPAIR)).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t < Duration::from_secs(86_400));
    if !is_own() || today { Vec::new() } else { lacking_in(&home) }
}

fn lacking_in(home: &Path) -> Vec<&'static str> {
    let installed = home.join("tlpkg").join("tlpobj");
    if !installed.is_dir() {
        return Vec::new();
    }
    EXTRA.iter().copied().filter(|p| !installed.join(format!("{p}.tlpobj")).is_file()).collect()
}

/// Installs packages in our TeX (blocking).
pub fn repair(packages: &[&str]) -> Result<(), String> {
    let _one = PACKAGES.lock();
    let home = home();
    let bin = programs(&home).ok_or("no TeX")?;
    let _ = fs::write(home.join(REPAIR), "");
    add(&home, &bin, packages)
}

/// What came of looking for some files.
#[derive(Debug, Default, PartialEq)]
pub struct Added {
    pub packages: Vec<String>,
    /// Files no package has: usually a typo.
    pub unknown: Vec<String>,
}

/// Installs the packages that have these files (blocking).
pub fn add_files(files: &[String]) -> Result<Added, String> {
    if files.is_empty() {
        return Ok(Added::default());
    }
    let _one = PACKAGES.lock();
    let home = home();
    let bin = programs(&home).ok_or("no TeX")?;
    // `tlmgr` keeps the list of everything there is; reading it takes far less
    // than asking for each file, which is only done for those not in it.
    let list = fs::read_dir(home.join("tlpkg")).ok().and_then(|d| d.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("texlive.tlpdb.main")))).and_then(|p| fs::read_to_string(p).ok());
    let mut added = Added::default();
    for file in files {
        let known = list.as_deref().and_then(|db| crate::missing::lookup_in(db, file)).map(|p| p.package);
        let package = match known {
            Some(p) => Some(p),
            None => package_with(&tlmgr(&home, &bin, &["search", "--global", "--file", &format!("/{file}")])?, file),
        };
        match package {
            None => added.unknown.push(file.clone()),
            Some(p) if !added.packages.contains(&p) => added.packages.push(p),
            Some(_) => {}
        }
    }
    if !added.packages.is_empty() {
        add(&home, &bin, &added.packages.iter().map(String::as_str).collect::<Vec<_>>())?;
    }
    Ok(added)
}

/// Which package has the file, from what `tlmgr search --file` prints.
fn package_with(text: &str, file: &str) -> Option<String> {
    let mut current = "";
    for line in text.lines() {
        if let Some(path) = line.strip_prefix(['\t', ' ']) {
            if !current.contains('.') && crate::missing::is_it(path.trim(), file) {
                return Some(current.to_string());
            }
        } else if let Some(name) = line.strip_suffix(':') {
            current = name;
        }
    }
    None
}

/// Files our TeX doesn't have among those the document loads. Several at once:
/// a build only tells the first one.
pub fn not_installed(files: Vec<String>) -> Vec<String> {
    if files.is_empty() {
        return files;
    }
    let mut cmd = compiler::command("kpsewhich");
    cmd.args(&files);
    let Ok(out) = compiler::run(cmd, Duration::from_secs(30)) else { return Vec::new() };
    let found = String::from_utf8_lossy(&out.stdout).into_owned();
    let found: Vec<&str> = found.lines().filter_map(|l| l.trim().rsplit(['/', '\\']).next()).collect();
    files.into_iter().filter(|f| !found.contains(&f.as_str())).collect()
}

pub fn remove() -> io::Result<()> {
    let result = fs::remove_dir_all(home());
    detect();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_curl_and_tlmgr_say() {
        assert_eq!(content_length("HTTP/2 302\r\ncontent-length: 0\r\n\r\nHTTP/2 200\r\nContent-Length: 152000123\r\n"), Some(152000123));
        assert_eq!(content_length("HTTP/2 404\r\n"), None);
        assert_eq!(year_in("TeX Live (https://tug.org/texlive) version 2026\n"), Some("2026"));
        let found = "tlmgr: package repository https://tlnet.yihui.org (verified)\nother:\n\ttexmf-dist/doc/latex/other/simplekv.tex\nsimplekv:\n\ttexmf-dist/tex/generic/simplekv/simplekv.tex\n";
        assert_eq!(package_with(found, "simplekv.tex").as_deref(), Some("simplekv"));
        assert_eq!(package_with(found, "kv.tex"), None);
        assert!(asset("v2026.12.04").is_some());
    }

    #[test]
    fn notices_packages_left_out() {
        let home = std::env::temp_dir().join(format!("rutex-lacking-{}", std::process::id()));
        // A TeX that doesn't keep the list is left alone.
        assert!(lacking_in(&home).is_empty());
        let list = home.join("tlpkg/tlpobj");
        fs::create_dir_all(&list).unwrap();
        assert_eq!(lacking_in(&home), EXTRA);
        EXTRA.iter().filter(|p| **p != "cm-super").for_each(|p| fs::write(list.join(format!("{p}.tlpobj")), "").unwrap());
        assert_eq!(lacking_in(&home), ["cm-super"]);
        fs::remove_dir_all(home).unwrap();
    }

    /// Downloads and installs the real thing, in a folder of its own, and then
    /// a package. RUTEX_TEST_TEX says where; run it with `--ignored`.
    #[test]
    #[ignore = "downloads 150 MB"]
    fn installs_tex() {
        let home = PathBuf::from(std::env::var_os("RUTEX_TEST_TEX").expect("RUTEX_TEST_TEX")).join("tex");
        let seen = std::cell::Cell::new(0);
        install_in(&home, &|s| {
            if let Step::Download(n, total) = s {
                assert!(n <= total);
                seen.set(seen.get() + 1);
            }
        })
        .unwrap();
        assert!(seen.get() > 0 && home.join(READY).is_file());
        assert!(lacking_in(&home).is_empty(), "{:?}", lacking_in(&home));
        let bin = programs(&home).unwrap();
        add(&home, &bin, &["simplekv"]).unwrap();
        assert!(home.join("texmf-dist/tex/generic/simplekv/simplekv.tex").is_file());
        assert!(add(&home, &bin, &["not-a-package-xyz"]).is_err());
    }

    /// Cancelled in the middle of the download: it stops at once, leaves nothing
    /// running and what was downloaded serves the next time.
    #[test]
    #[ignore = "needs the network"]
    fn can_be_cancelled() {
        let home = std::env::temp_dir().join(format!("rutex-cancel-{}", std::process::id())).join("tex");
        let start = std::time::Instant::now();
        let result = install_in(&home, &|s| if matches!(s, Step::Download(n, _) if n > 0) { cancel() });
        CANCEL.store(false, Ordering::Relaxed);
        assert!(result.is_err() && !home.exists() && start.elapsed() < Duration::from_secs(20));
        let left: Vec<PathBuf> = fs::read_dir(home.parent().unwrap()).unwrap().flatten().map(|e| e.path()).collect();
        assert!(left.len() == 1 && left[0].extension().is_some_and(|e| e == "part"), "{left:?}");
        fs::remove_dir_all(home.parent().unwrap()).unwrap();
    }

    /// With a TeX of another year (a TinyTeX unpacked there), packages come from
    /// the archive of that year.
    #[test]
    #[ignore = "needs an old TinyTeX in RUTEX_TEST_OLD_TEX"]
    fn goes_on_with_last_year() {
        let home = PathBuf::from(std::env::var_os("RUTEX_TEST_OLD_TEX").expect("RUTEX_TEST_OLD_TEX"));
        let bin = programs(&home).unwrap();
        add(&home, &bin, &["simplekv"]).unwrap();
        assert!(home.join("texmf-dist/tex/generic/simplekv/simplekv.sty").is_file());
    }
}
