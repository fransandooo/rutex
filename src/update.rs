//! Updates of rutex itself, from the releases on GitHub. Each release has a small
//! `updates.txt` with its version and the SHA-256 of its files: asking for it is
//! one request, without accounts nor limits.
//!
//! Nothing is replaced under a rutex that is open. The AppImage is a single file,
//! which can be changed at once (the one running keeps the old one); on macOS and
//! Windows what was downloaded is put in its place when rutex closes.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gtk::glib;

use crate::compiler;
use crate::i18n::tr;
use crate::platform;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/fransandooo/rutex/releases";
/// Where a person can get the latest version.
pub const PAGE: &str = "https://github.com/fransandooo/rutex/releases/latest";

/// The new app, next to the one there is until they change places.
const MAC_NEW: &str = ".rutex-update.app";

/// Times it is tried to put a version in its place before leaving it to the user.
const MAX_TRIES: u32 = 3;

static STOP: AtomicBool = AtomicBool::new(false);
/// What `apply` has to put in its place when rutex closes, and its version.
static PENDING: Mutex<Option<(Place, PathBuf, String)>> = Mutex::new(None);

/// How this rutex was installed, if it is a way that can update itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    AppImage(PathBuf),
    /// The `rutex.app` folder.
    Mac(PathBuf),
    /// The one of the installer.
    Windows,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// Checksum and name of each file.
    files: Vec<(String, String)>,
}

pub enum Outcome {
    /// Next time rutex opens it will be that version.
    Ready,
    /// This installation has to be updated by hand.
    Manual,
}

/// None: built from the source, from a package manager, or in a folder that
/// can't be written to.
pub fn place() -> Option<Place> {
    let exe = std::env::current_exe().ok()?;
    if cfg!(target_os = "macos") {
        // rutex.app/Contents/MacOS/rutex. Opened from the .dmg, or before being
        // moved out of Downloads, macOS runs it from a read-only place.
        let app = exe.ancestors().nth(3).filter(|a| a.extension().is_some_and(|e| e == "app"))?;
        can_write(app.parent()?).then(|| Place::Mac(app.to_path_buf()))
    } else if cfg!(windows) {
        exe.ancestors().nth(2).is_some_and(|d| d.join("unins000.exe").is_file()).then_some(Place::Windows)
    } else {
        // Programs opened from another AppImage inherit its variables.
        let inside = PathBuf::from(std::env::var_os("APPDIR")?);
        let file = platform::canonical(Path::new(&std::env::var_os("APPIMAGE")?)).ok()?;
        (exe.starts_with(&inside) && file.is_file() && can_write(file.parent()?)).then_some(Place::AppImage(file))
    }
}

fn can_write(dir: &Path) -> bool {
    let probe = dir.join(format!(".rutex-{}", std::process::id()));
    let ok = fs::write(&probe, "").is_ok();
    let _ = fs::remove_file(probe);
    ok
}

/// The file of a release for this system.
fn asset() -> String {
    match std::env::consts::OS {
        "windows" => "rutex-windows-setup.exe".into(),
        "macos" => format!("rutex-macos-{}.dmg", if cfg!(target_arch = "aarch64") { "arm64" } else { std::env::consts::ARCH }),
        _ => format!("rutex-linux-{}.AppImage", std::env::consts::ARCH),
    }
}

/// RUTEX_UPDATES points to another place, to try updates without publishing them.
fn releases() -> String {
    std::env::var("RUTEX_UPDATES").unwrap_or_else(|_| RELEASES.into())
}

fn folder() -> PathBuf {
    platform::cache_dir().join("update")
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}

fn is_newer(version: &str, than: &str) -> bool {
    numbers(version).zip(numbers(than)).is_some_and(|(a, b)| a > b)
}

/// `version 0.4.0`, and then what `sha256sum` prints.
fn parse(text: &str) -> Option<Release> {
    let mut lines = text.lines();
    let version = lines.next()?.strip_prefix("version ")?.trim().to_string();
    numbers(&version)?;
    let files = lines
        .filter_map(|l| l.split_once(char::is_whitespace))
        .map(|(sum, name)| (sum.to_ascii_lowercase(), name.trim_start_matches([' ', '*']).trim().to_string()))
        .filter(|(sum, _)| sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()))
        .collect();
    Some(Release { version, files })
}

/// The latest version, if it is newer than this one (blocking).
pub fn check() -> Result<Option<Release>, String> {
    let offline = || tr("Could not look for updates. Check your connection and try again.").to_string();
    let mut ask = compiler::command("curl");
    ask.args(crate::tex::SAFE).args(["-sfL", "--connect-timeout", "20", "--max-filesize", "100000"]).arg(format!("{}/latest/download/updates.txt", releases()));
    let out = compiler::run(ask, Duration::from_secs(60)).map_err(|_| offline())?;
    if !out.status.success() {
        return Err(offline());
    }
    let release = parse(&String::from_utf8_lossy(&out.stdout)).ok_or_else(offline)?;
    if is_newer(&release.version, VERSION) {
        return Ok(Some(release));
    }
    // This is the latest: what was downloaded to get here is of no use now.
    let _ = fs::remove_dir_all(folder());
    if let Some(Place::Mac(app)) = place() {
        let _ = fs::remove_dir_all(app.with_file_name(MAC_NEW));
    }
    Ok(None)
}

/// Downloads a version, checks it and leaves it ready (blocking).
pub fn fetch(release: &Release) -> Result<Outcome, String> {
    let name = asset();
    let Some(place) = place() else { return Ok(Outcome::Manual) };
    let Some((sum, _)) = release.files.iter().find(|(_, n)| *n == name) else { return Ok(Outcome::Manual) };
    let failed = || tr("Could not download the update. It will be tried again next time.").to_string();
    let dir = folder();
    if tries(&dir, &release.version) >= MAX_TRIES {
        return Ok(Outcome::Manual);
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}-{name}", release.version));
    // Of other versions, nothing is needed.
    for old in fs::read_dir(&dir).into_iter().flatten().flatten().filter(|e| !e.file_name().to_string_lossy().starts_with(&format!("{}-", release.version))) {
        let _ = fs::remove_file(old.path());
    }
    if !file.is_file() {
        let url = format!("{}/download/v{}/{name}", releases(), release.version);
        crate::tex::download(&url, &file, &STOP, &|_, _| {}).map_err(|_| failed())?;
    }
    if sha256(&file).map_err(|e| e.to_string())? != *sum {
        let _ = fs::remove_file(&file);
        return Err(failed());
    }
    match &place {
        Place::AppImage(target) => {
            replace_file(&file, target).map_err(|e| e.to_string())?;
            let _ = fs::remove_dir_all(&dir);
        }
        Place::Mac(app) => {
            let new = unpack_dmg(&file, app)?;
            *PENDING.lock().unwrap() = Some((place, new, release.version.clone()));
        }
        Place::Windows => *PENDING.lock().unwrap() = Some((place, file, release.version.clone())),
    }
    Ok(Outcome::Ready)
}

fn sha256(file: &Path) -> io::Result<String> {
    let mut sum = glib::Checksum::new(glib::ChecksumType::Sha256).ok_or_else(|| io::Error::other("no SHA-256"))?;
    let mut file = fs::File::open(file)?;
    let mut buffer = vec![0; 1 << 20];
    loop {
        match file.read(&mut buffer)? {
            0 => return sum.string().ok_or_else(|| io::Error::other("no SHA-256")),
            n => sum.update(&buffer[..n]),
        }
    }
}

/// Puts a file in the place of another one in a single step: whoever has the
/// old one open keeps it, and there is always a whole one.
fn replace_file(new: &Path, target: &Path) -> io::Result<()> {
    let beside = target.with_file_name(".rutex-update");
    let result = (|| {
        fs::copy(new, &beside)?;
        fs::OpenOptions::new().write(true).open(&beside)?.sync_all()?;
        fs::set_permissions(&beside, fs::metadata(target)?.permissions())?;
        fs::rename(&beside, target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&beside);
    }
    result
}

/// Copies the app in the .dmg next to the one there is, where putting one in the
/// place of the other is only changing names.
fn unpack_dmg(dmg: &Path, app: &Path) -> Result<PathBuf, String> {
    let run = |program: &str, args: &[&std::ffi::OsStr]| -> Result<(), String> {
        let mut cmd = compiler::command(program);
        cmd.args(args);
        let out = compiler::run(cmd, Duration::from_secs(300)).map_err(|e| e.to_string())?;
        if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
    };
    let new = app.with_file_name(MAC_NEW);
    let _ = fs::remove_dir_all(&new);
    let mount = folder().join(format!("mount-{}", std::process::id()));
    fs::create_dir_all(&mount).map_err(|e| e.to_string())?;
    run("hdiutil", &["attach".as_ref(), "-quiet".as_ref(), "-nobrowse".as_ref(), "-readonly".as_ref(), "-mountpoint".as_ref(), mount.as_ref(), dmg.as_ref()])?;
    let copied = run("ditto", &[mount.join("rutex.app").as_ref(), new.as_ref()]).and_then(|()| run("codesign", &["--verify".as_ref(), "--deep".as_ref(), new.as_ref()]));
    let _ = run("hdiutil", &["detach".as_ref(), "-quiet".as_ref(), "-force".as_ref(), mount.as_ref()]);
    let _ = fs::remove_dir(&mount);
    if copied.is_err() {
        let _ = fs::remove_dir_all(&new);
    }
    copied.map(|()| new)
}

/// Changes one folder for another, or leaves everything as it was.
fn swap_folder(new: &Path, target: &Path) -> io::Result<()> {
    let old = target.with_file_name(".rutex-old.app");
    let _ = fs::remove_dir_all(&old);
    fs::rename(target, &old)?;
    if let Err(e) = fs::rename(new, target) {
        fs::rename(&old, target)?;
        return Err(e);
    }
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// Times that version was put in its place, and yet here we are.
fn tries(dir: &Path, version: &str) -> u32 {
    fs::read_to_string(dir.join(format!("{version}-tries"))).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0)
}

/// Stops a download, which goes on from there the next time.
pub fn cancel() {
    STOP.store(true, Ordering::Relaxed);
}

/// The last thing rutex does: puts the new version in its place, if there is one.
pub fn apply() {
    let Some((place, new, version)) = PENDING.lock().unwrap().take() else { return };
    let dir = folder();
    let _ = fs::write(dir.join(format!("{version}-tries")), (tries(&dir, &version) + 1).to_string());
    match place {
        Place::Mac(app) => drop(swap_folder(&new, &app)),
        Place::Windows => {
            // On its own, since rutex is closing. It waits for its files to be
            // free, and must not be itself in the folder it has to replace.
            let _ = std::process::Command::new(&new).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/NOCLOSEAPPLICATIONS"]).current_dir(&dir).spawn();
        }
        Place::AppImage(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.4.0", "0.3.1") && is_newer("0.10.0", "0.9.9") && is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.3.1", "0.3.1") && !is_newer("0.3.0", "0.3.1"));
        assert!(!is_newer("0.4", "0.3.1") && !is_newer("0.4.0.1", "0.3.1") && !is_newer("../0.4.0", "0.3.1"));
        assert!(numbers(VERSION).is_some());
    }

    #[test]
    fn reads_the_list_of_a_release() {
        let sum = "8115f0a5fca0b6d3a6685b1202ef149ad890459dbc4c33c7c69167f351aa07dc";
        let r = parse(&format!("version 0.4.0\n{sum}  rutex-linux-x86_64.AppImage\n{} *rutex-windows-setup.exe\nxyz  other\n", sum.to_uppercase())).unwrap();
        assert_eq!(r.version, "0.4.0");
        assert_eq!(r.files, [(sum.to_string(), "rutex-linux-x86_64.AppImage".to_string()), (sum.to_string(), "rutex-windows-setup.exe".to_string())]);
        assert_eq!(parse("<html>404</html>"), None);
        assert_eq!(parse("version ../../x\n"), None);
    }

    #[test]
    fn replaces_and_checks_files() {
        let dir = std::env::temp_dir().join(format!("rutex-update-{}", std::process::id()));
        fs::create_dir_all(dir.join("a.app")).unwrap();
        fs::create_dir_all(dir.join("b.app")).unwrap();
        let (new, old) = (dir.join("new"), dir.join("old"));
        fs::write(&new, "abc").unwrap();
        fs::write(&old, "x").unwrap();
        assert_eq!(sha256(&new).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        replace_file(&new, &old).unwrap();
        assert_eq!(fs::read_to_string(&old).unwrap(), "abc");

        fs::write(dir.join("b.app/new"), "").unwrap();
        swap_folder(&dir.join("b.app"), &dir.join("a.app")).unwrap();
        assert!(dir.join("a.app/new").is_file() && !dir.join("b.app").exists() && !dir.join(".rutex-old.app").exists());
        // Without a new one, the old one stays.
        assert!(swap_folder(&dir.join("b.app"), &dir.join("a.app")).is_err());
        assert!(dir.join("a.app/new").is_file());
        fs::remove_dir_all(dir).unwrap();
    }
}
