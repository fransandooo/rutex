//! The project on the phone: a small web page served by rutex itself on the
//! local network, with the PDF (it updates when the document is built), the
//! outline, the problems and, if allowed, the text.
//!
//! Nothing goes through the Internet and nothing is served until it is asked
//! for. The address carries a random key and only devices of a private network
//! are answered. It is plain HTTP: enough for a home network, and the dialog
//! says so. This module doesn't touch the interface or the files: writing is
//! asked to the window (`Ask`), which knows what is being edited.

use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use gtk::cairo;

const PAGE: &str = include_str!("phone.html");
const ICON: &str = include_str!("../data/dev.fran.Rutex.svg");
/// A fixed port, so a firewall rule or a home screen icon keeps working.
pub const PORT: u16 = 47110;
const MAX_TEXT: usize = 4 << 20;
const MAX_PHOTO: usize = 20 << 20;
const MAX_CLIENTS: usize = 24;
/// Of a single device: a browser opens about seven.
const MAX_PER_DEVICE: usize = 14;

/// What the phone shows; the window sends a new one when something changes.
#[derive(Clone, Default, PartialEq)]
pub struct State {
    pub name: String,
    pub spanish: bool,
    /// ok, warning, error or busy.
    pub status: &'static str,
    pub text: String,
    pub main: String,
    pub files: Vec<String>,
    /// (title, level, file, line)
    pub outline: Vec<(String, u8, String, u32)>,
    /// (is an error, message, file, line)
    pub issues: Vec<(bool, String, String, u32)>,
    pub pdf: Option<PathBuf>,
    /// Changes with each build: tells the pages apart in the phone's cache.
    pub pdf_stamp: u64,
    pub edit: bool,
}

/// Things only the window can do. Each one answers through its channel.
pub enum Ask {
    /// Page where a line of the text ended up.
    Locate { file: String, line: u32, reply: Sender<Option<usize>> },
    Save { file: String, base: String, text: String, reply: Sender<Saved> },
    /// A JPEG; answers with the LaTeX that shows it.
    Photo { data: Vec<u8>, reply: Sender<Option<String>> },
}

pub enum Saved {
    /// Saved: how the file is now.
    Ok(String),
    /// Somebody changed it meanwhile: its text now.
    Changed(String),
    Failed,
}

struct Shared {
    key: String,
    state: Mutex<(u64, State)>,
    changed: Condvar,
    stop: AtomicBool,
    /// Open connections of each device.
    clients: Mutex<HashMap<IpAddr, usize>>,
    last_seen: Mutex<Option<Instant>>,
    ask: async_channel::Sender<Ask>,
    render: Mutex<Sender<Job>>,
    root: PathBuf,
}

pub struct Server {
    shared: Arc<Shared>,
    address: SocketAddr,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Server {
    /// Starts serving on this computer's local address.
    pub fn start(ip: Ipv4Addr, key: String, root: PathBuf, ask: async_channel::Sender<Ask>) -> io::Result<Server> {
        // Two projects can be shared at once: the second one takes another port.
        let listener = TcpListener::bind((ip, PORT)).or_else(|_| TcpListener::bind((ip, 0)))?;
        let address = listener.local_addr()?;
        let (render, jobs) = mpsc::channel();
        let shared = Arc::new(Shared {
            key,
            state: Mutex::new((1, State::default())),
            changed: Condvar::new(),
            stop: AtomicBool::new(false),
            clients: Mutex::default(),
            last_seen: Mutex::new(None),
            ask,
            render: Mutex::new(render),
            root,
        });
        let painter = std::thread::Builder::new().name("phone-pages".into()).spawn(move || paint(jobs))?;
        let s = shared.clone();
        let listen = std::thread::Builder::new().name("phone".into()).spawn(move || {
            for stream in listener.incoming() {
                if s.stop.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let Some(device) = stream.peer_addr().ok().map(|a| a.ip()).filter(|ip| is_private(*ip)) else { continue };
                {
                    let mut clients = s.clients.lock().unwrap();
                    if clients.values().sum::<usize>() >= MAX_CLIENTS || clients.get(&device).is_some_and(|n| *n >= MAX_PER_DEVICE) {
                        continue;
                    }
                    *clients.entry(device).or_default() += 1;
                }
                let c = s.clone();
                std::thread::spawn(move || {
                    let _ = serve(&c, stream);
                    let mut clients = c.clients.lock().unwrap();
                    if let Some(n) = clients.get_mut(&device) {
                        *n -= 1;
                    }
                    clients.retain(|_, n| *n > 0);
                });
            }
        })?;
        Ok(Server { shared, address, threads: vec![listen, painter] })
    }

    pub fn url(&self) -> String {
        format!("http://{}/{}/", self.address, self.shared.key)
    }

    pub fn ip(&self) -> IpAddr {
        self.address.ip()
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    pub fn update(&self, state: State) {
        let mut now = self.shared.state.lock().unwrap();
        if now.1 != state {
            *now = (now.0 + 1, state);
            self.shared.changed.notify_all();
        }
    }

    #[cfg(test)]
    pub fn state(&self) -> State {
        self.shared.state.lock().unwrap().1.clone()
    }

    /// A phone has asked for something in the last half minute.
    pub fn connected(&self) -> bool {
        self.shared.last_seen.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(35))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.changed.notify_all();
        // Wakes up the listener, and closes the painter's channel so it lets go
        // of its Poppler document before the program ends.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(500));
        *self.shared.render.lock().unwrap() = mpsc::channel().0;
        // If the computer has changed network, that address no longer leads
        // here and the listener doesn't wake up. It holds nothing: leave it.
        let limit = Instant::now() + Duration::from_millis(600);
        for t in self.threads.drain(..) {
            while !t.is_finished() && Instant::now() < limit {
                std::thread::sleep(Duration::from_millis(5));
            }
            if t.is_finished() {
                let _ = t.join();
            }
        }
    }
}

/// The address of this computer in the local network. Nothing is sent: it only
/// asks the system which way it would go out.
pub fn local_ip() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if is_private(IpAddr::V4(ip)) && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

fn is_private(ip: IpAddr) -> bool {
    match ip {
        // 100.64.0.0/10 is what Tailscale and similar private networks use.
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xC0 == 64),
        IpAddr::V6(ip) => ip.is_loopback(),
    }
}

/// 128 random bits. Without them there is no server: never a guessable key.
pub fn new_key() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Tells two versions of a text apart (FNV-1a).
pub fn hash(text: &str) -> String {
    format!("{:016x}", text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)))
}

struct Request {
    post: bool,
    path: String,
    query: HashMap<String, String>,
    body: Vec<u8>,
}

/// A connection with a time limit for everything it sends, not for each piece:
/// otherwise a device sending a byte now and then would hold it forever.
struct Timed<'a> {
    stream: &'a TcpStream,
    until: Instant,
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buf)
    }
}

fn read_request(stream: &TcpStream, key: &str) -> Option<Request> {
    let mut reader = BufReader::new(Timed { stream, until: Instant::now() + Duration::from_secs(10) });
    let mut head = String::new();
    // Headers of 16 KB at most, whatever is sent.
    let mut limited = (&mut reader).take(16 << 10);
    loop {
        let before = head.len();
        limited.read_line(&mut head).ok()?;
        if head.len() == before || !head.ends_with('\n') {
            return None;
        }
        if &head[before..] == "\r\n" {
            break;
        }
    }
    let mut lines = head.lines();
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?, first.next()?);
    // Without the key there is no answer at all, and no body is read.
    let rest = target.strip_prefix('/')?;
    let (given, rest) = rest.split_once('/')?;
    let same = given.len() == key.len() && given.bytes().zip(key.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
    if !same {
        return None;
    }
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let query = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), unescape(v))).collect();
    let post = method == "POST";
    let mut body = Vec::new();
    if post {
        let length: usize = lines.filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("content-length"))?.1.trim().parse().ok()?;
        if length > if path == "photo" { MAX_PHOTO } else { MAX_TEXT } {
            return None;
        }
        // It has the key: time enough for a photo over a bad Wi-Fi.
        reader.get_mut().until = Instant::now() + Duration::from_secs(90);
        (&mut reader).take(length as u64).read_to_end(&mut body).ok()?;
        if body.len() != length {
            return None;
        }
    }
    Some(Request { post, path: path.to_string(), query, body })
}

fn unescape(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn reply(mut stream: &TcpStream, code: &str, kind: &str, extra: &str, body: &[u8]) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: default-src 'none'; img-src 'self' blob:; connect-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\r\n{extra}\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

const FRESH: &str = "Cache-Control: no-store\r\n";

fn serve(shared: &Shared, stream: TcpStream) -> io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(20)))?;
    let s = &stream;
    let missing = || reply(s, "404 Not Found", "text/plain", FRESH, b"");
    let json = |code: &str, body: String| reply(s, code, "application/json", FRESH, body.as_bytes());
    let Some(rq) = read_request(s, &shared.key) else { return missing() };
    *shared.last_seen.lock().unwrap() = Some(Instant::now());
    let state = || shared.state.lock().unwrap().1.clone();
    let get = |k: &str| rq.query.get(k).map(String::as_str).unwrap_or("");

    match (rq.post, rq.path.as_str()) {
        (false, "") => reply(s, "200 OK", "text/html; charset=utf-8", FRESH, PAGE.as_bytes()),
        (false, "icon.svg") => reply(s, "200 OK", "image/svg+xml", "", ICON.as_bytes()),
        (false, "state") => {
            let (version, state) = wait(shared, get("v").parse().unwrap_or(0));
            let sizes = ask_painter(shared, &state, None).map(|a| a.sizes).unwrap_or_default();
            json("200 OK", state_json(version, &state, &sizes))
        }
        (false, "pdf") => match state().pdf.and_then(|p| std::fs::read(p).ok()) {
            Some(data) => {
                let name: String = state().name.chars().map(|c| if c.is_ascii_alphanumeric() || "-_ ".contains(c) { c } else { '_' }).collect();
                reply(s, "200 OK", "application/pdf", &format!("{FRESH}Content-Disposition: inline; filename=\"{name}.pdf\"\r\n"), &data)
            }
            None => missing(),
        },
        (false, "locate") => {
            let (tx, rx) = mpsc::channel();
            let _ = shared.ask.send_blocking(Ask::Locate { file: get("file").into(), line: get("line").parse().unwrap_or(1), reply: tx });
            let page = rx.recv_timeout(Duration::from_secs(8)).ok().flatten();
            json("200 OK", format!("{{\"page\":{}}}", page.map_or("null".into(), |p| p.to_string())))
        }
        // Only files of the project's own list: no paths to anywhere else.
        (post, "file") if state().files.iter().any(|f| f == get("path")) => {
            if !post {
                return match std::fs::read_to_string(shared.root.join(get("path"))) {
                    Ok(text) => json("200 OK", file_json(&text)),
                    Err(_) => missing(),
                };
            }
            let Ok(text) = String::from_utf8(rq.body) else { return missing() };
            if !state().edit {
                return json("403 Forbidden", "{}".into());
            }
            let (tx, rx) = mpsc::channel();
            let _ = shared.ask.send_blocking(Ask::Save { file: rq.query["path"].clone(), base: rq.query.get("base").cloned().unwrap_or_default(), text, reply: tx });
            match rx.recv_timeout(Duration::from_secs(8)) {
                Ok(Saved::Ok(text)) => json("200 OK", format!("{{\"hash\":\"{}\"}}", hash(&text))),
                Ok(Saved::Changed(text)) => json("409 Conflict", file_json(&text)),
                _ => json("500 Internal Server Error", "{}".into()),
            }
        }
        (true, "photo") => {
            // JPEG and nothing else.
            if !state().edit || !rq.body.starts_with(&[0xFF, 0xD8, 0xFF]) {
                return json("403 Forbidden", "{}".into());
            }
            let (tx, rx) = mpsc::channel();
            let _ = shared.ask.send_blocking(Ask::Photo { data: rq.body, reply: tx });
            match rx.recv_timeout(Duration::from_secs(8)) {
                Ok(Some(snippet)) => json("200 OK", format!("{{\"snippet\":{}}}", quote(&snippet))),
                _ => json("500 Internal Server Error", "{}".into()),
            }
        }
        (false, path) => {
            let page = path.strip_prefix("page/").and_then(|n| n.parse().ok());
            let Some(page) = page else { return missing() };
            let width = get("w").parse().unwrap_or(900).clamp(100, 2400);
            match ask_painter(shared, &state(), Some((page, width))).and_then(|a| a.png) {
                Some(png) => reply(s, "200 OK", "image/png", "Cache-Control: private, max-age=86400\r\n", &png),
                None => missing(),
            }
        }
        _ => missing(),
    }
}

/// The state, as soon as it is not the one the phone already has. Every so often
/// it answers anyway, so a phone that left doesn't hold a thread.
fn wait(shared: &Shared, known: u64) -> (u64, State) {
    let now = shared.state.lock().unwrap();
    let (now, _) = shared.changed.wait_timeout_while(now, Duration::from_secs(25), |s| s.0 == known && !shared.stop.load(Ordering::Relaxed)).unwrap();
    now.clone()
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 || matches!(c, '\u{2028}' | '\u{2029}') => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn file_json(text: &str) -> String {
    format!("{{\"hash\":\"{}\",\"text\":{}}}", hash(text), quote(text))
}

fn state_json(version: u64, s: &State, sizes: &[(f64, f64)]) -> String {
    let join = |items: Vec<String>| format!("[{}]", items.join(","));
    format!(
        "{{\"version\":{version},\"lang\":\"{}\",\"name\":{},\"status\":\"{}\",\"text\":{},\"main\":{},\"edit\":{},\"pdf\":{},\"files\":{},\"outline\":{},\"issues\":{},\"pages\":{}}}",
        if s.spanish { "es" } else { "en" },
        quote(&s.name),
        s.status,
        quote(&s.text),
        quote(&s.main),
        s.edit,
        // As text: it doesn't fit in a JavaScript number.
        quote(&s.pdf_stamp.to_string()),
        join(s.files.iter().map(|f| quote(f)).collect()),
        join(s.outline.iter().map(|(t, l, f, n)| format!("{{\"title\":{},\"level\":{l},\"file\":{},\"line\":{n}}}", quote(t), quote(f))).collect()),
        join(s.issues.iter().map(|(e, m, f, n)| format!("{{\"error\":{e},\"message\":{},\"file\":{},\"line\":{n}}}", quote(m), quote(f))).collect()),
        join(sizes.iter().map(|(w, h)| format!("[{w:.1},{h:.1}]")).collect()),
    )
}

/// Work for the thread that has the Poppler document (it can't be shared).
struct Job {
    pdf: PathBuf,
    stamp: u64,
    page: Option<(usize, i32)>,
    reply: Sender<Answer>,
}

struct Answer {
    sizes: Vec<(f64, f64)>,
    png: Option<Vec<u8>>,
}

fn ask_painter(shared: &Shared, state: &State, page: Option<(usize, i32)>) -> Option<Answer> {
    let (tx, rx) = mpsc::channel();
    let job = Job { pdf: state.pdf.clone()?, stamp: state.pdf_stamp, page, reply: tx };
    shared.render.lock().unwrap().send(job).ok()?;
    rx.recv_timeout(Duration::from_secs(15)).ok()
}

fn paint(jobs: mpsc::Receiver<Job>) {
    let mut open: Option<(PathBuf, u64, poppler::Document)> = None;
    let mut done: VecDeque<((usize, i32), Vec<u8>)> = VecDeque::new();
    for job in jobs {
        if open.as_ref().is_none_or(|(p, s, _)| *p != job.pdf || *s != job.stamp) {
            // Read whole: the build may rewrite the file at any moment.
            let doc = std::fs::read(&job.pdf).ok().and_then(|data| poppler::Document::from_bytes(&gtk::glib::Bytes::from_owned(data), None).ok());
            if let Some(doc) = doc {
                open = Some((job.pdf.clone(), job.stamp, doc));
                done.clear();
            }
        }
        let Some((_, _, doc)) = &open else { continue };
        let png = job.page.and_then(|at| {
            if let Some((_, png)) = done.iter().find(|(k, _)| *k == at) {
                return Some(png.clone());
            }
            let png = render(doc, at.0, at.1)?;
            done.push_back((at, png.clone()));
            if done.len() > 24 {
                done.pop_front();
            }
            Some(png)
        });
        let sizes = if job.page.is_none() { (0..doc.n_pages()).filter_map(|i| doc.page(i)).map(|p| p.size()).collect() } else { Vec::new() };
        let _ = job.reply.send(Answer { sizes, png });
    }
}

fn render(doc: &poppler::Document, page: usize, width: i32) -> Option<Vec<u8>> {
    let page = doc.page(i32::try_from(page).ok()?)?;
    let (w, h) = page.size();
    let scale = f64::from(width) / w;
    let height = (h * scale).round().clamp(1.0, 8000.0) as i32;
    let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, width, height).ok()?;
    let cr = cairo::Context::new(&surface).ok()?;
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.paint().ok()?;
    cr.scale(scale, scale);
    page.render(&cr);
    drop(cr);
    let mut png = Vec::new();
    surface.write_to_png(&mut png).ok()?;
    Some(png)
}

/// The address as a QR code: rows of dark squares.
pub fn qr(text: &str) -> Option<Vec<Vec<bool>>> {
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    let n = code.size();
    Some((0..n).map(|y| (0..n).map(|x| code.get_module(x, y)).collect()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(server: &Server, text: String) -> (String, Vec<u8>) {
        let mut s = TcpStream::connect(server.address).unwrap();
        s.write_all(text.as_bytes()).unwrap();
        let mut all = Vec::new();
        let _ = s.read_to_end(&mut all);
        let cut = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(0);
        (String::from_utf8_lossy(&all[..cut]).into_owned(), all.get(cut + 4..).unwrap_or_default().to_vec())
    }

    fn setup(name: &str) -> (PathBuf, Server, async_channel::Receiver<Ask>, String) {
        let root = std::env::temp_dir().join(format!("rutex-phone-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("main.tex"), "Año \"uno\"\n").unwrap();
        std::fs::write(root.join("secret.key"), "no").unwrap();
        let (tx, rx) = async_channel::unbounded();
        let server = Server::start(Ipv4Addr::LOCALHOST, new_key().unwrap(), root.clone(), tx).unwrap();
        server.update(State { name: "Tesis".into(), status: "ok", files: vec!["main.tex".into()], main: "main.tex".into(), ..State::default() });
        let base = format!("/{}/", server.shared.key);
        (root, server, rx, base)
    }

    #[test]
    fn only_answers_with_the_key_and_only_project_files() {
        let (root, server, _rx, base) = setup("read");
        let get = |path: &str| request(&server, format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n"));
        for bad in ["/", "/state", "/0000/", &format!("/{}/state", "0".repeat(32)), &format!("{base}../secret.key"), &format!("{base}nothing")] {
            assert!(get(bad).0.starts_with("HTTP/1.1 404"), "{bad}");
        }
        let (head, body) = get(&base);
        assert!(head.starts_with("HTTP/1.1 200") && head.contains("Content-Security-Policy"));
        assert_eq!(body, PAGE.as_bytes());
        let (_, body) = get(&format!("{base}file?path=main%2Etex"));
        assert_eq!(String::from_utf8(body).unwrap(), format!("{{\"hash\":\"{}\",\"text\":\"Año \\\"uno\\\"\\n\"}}", hash("Año \"uno\"\n")));
        for bad in ["secret.key", "..%2Fsecret.key", "%2Fetc%2Fpasswd", "./main.tex"] {
            assert!(get(&format!("{base}file?path={bad}")).0.starts_with("HTTP/1.1 404"), "{bad}");
        }
        let (_, body) = get(&format!("{base}state?v=0"));
        assert!(String::from_utf8(body).unwrap().contains("\"name\":\"Tesis\""));
        drop(server);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn writes_only_when_allowed() {
        let (root, server, rx, base) = setup("write");
        let post = |text: &str| request(&server, format!("POST {base}file?path=main.tex&base=1 HTTP/1.1\r\nContent-Length: {}\r\n\r\n{text}", text.len())).0;
        assert!(post("new").starts_with("HTTP/1.1 403"));
        assert!(rx.is_empty());
        server.update(State { edit: true, ..server.state() });
        let window = std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok(Ask::Save { base, text, reply, .. }) = rx.recv_blocking() else { panic!() };
                assert_eq!(base, "1");
                reply.send(if text == "new" { Saved::Ok(text) } else { Saved::Changed("other".into()) }).unwrap();
            }
        });
        assert!(post("new").starts_with("HTTP/1.1 200"));
        assert!(post("old").starts_with("HTTP/1.1 409"));
        window.join().unwrap();
        let huge = request(&server, format!("POST {base}file?path=main.tex HTTP/1.1\r\nContent-Length: 999999999\r\n\r\n")).0;
        assert!(huge.starts_with("HTTP/1.1 404"));
        drop(server);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A device that sends its request a bit at a time doesn't keep a place.
    #[test]
    fn slow_requests_end() {
        let stream = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut slow = TcpStream::connect(stream.local_addr().unwrap()).unwrap();
        let (served, _) = stream.accept().unwrap();
        let mut timed = Timed { stream: &served, until: Instant::now() + Duration::from_millis(300) };
        let start = Instant::now();
        let sender = std::thread::spawn(move || {
            while start.elapsed() < Duration::from_secs(2) && slow.write_all(b"x").is_ok() {
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let mut buf = [0; 8];
        while timed.read(&mut buf).is_ok() {}
        assert!(start.elapsed() < Duration::from_secs(1));
        drop(served);
        sender.join().unwrap();
    }

    /// Stopping must not freeze the window when the address is gone. Run it in
    /// a network of its own, which it breaks:
    /// `unshare -rn cargo test -- --ignored losing_the_network`
    #[test]
    #[ignore]
    fn stops_after_losing_the_network() {
        let ip = |args: &str| assert!(std::process::Command::new("ip").args(args.split(' ')).status().unwrap().success(), "{args}");
        assert!(!std::process::Command::new("ip").args(["route", "get", "1.1.1.1"]).output().unwrap().status.success(), "not in the real network");
        ip("link add rutex0 type dummy");
        ip("addr add 10.99.0.1/24 dev rutex0");
        ip("link set rutex0 up");
        let (tx, _rx) = async_channel::unbounded();
        let server = Server::start(Ipv4Addr::new(10, 99, 0, 1), new_key().unwrap(), std::env::temp_dir(), tx).unwrap();
        ip("addr del 10.99.0.1/24 dev rutex0");
        let start = Instant::now();
        drop(server);
        assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
    }

    #[test]
    fn private_networks_only() {
        for (ip, private) in [("192.168.1.4", true), ("10.0.0.2", true), ("127.0.0.1", true), ("100.80.1.1", true), ("8.8.8.8", false), ("100.128.0.1", false)] {
            assert_eq!(is_private(ip.parse().unwrap()), private, "{ip}");
        }
        assert_eq!(new_key().unwrap().len(), 32);
        assert_ne!(new_key().unwrap(), new_key().unwrap());
        assert!(qr("http://192.168.1.20:47110/x/").unwrap().len() >= 21);
    }
}
