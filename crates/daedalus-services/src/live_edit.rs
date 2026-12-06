//! Live Edit: a small file server on 127.0.0.1 that shows the editor's
//! text in the browser as it is typed, before it is saved.
//!
//! Only `std`: one accept thread, one thread per request, and a watcher
//! that polls modification times. The app pushes unsaved editor text with
//! [`LiveEditServer::set_unsaved`]; that text is served instead of the file
//! on disk until it is saved or the tab closes. HTML responses get a tiny
//! script that polls [`LIVE_PATH`] for `"<version> <reload>"`: when only
//! stylesheets changed since the page loaded, it swaps them in place (the
//! page keeps its scroll and state); otherwise it reloads.
//!
//! Safety: it binds the loopback address only, answers only GET/HEAD for a
//! `localhost`/`127.0.0.1` Host (no DNS rebinding), serves regular files
//! whose canonical path stays under the root (no `..`, no symlink escape),
//! and never runs anything from the project. It starts only on an explicit
//! user action.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, SystemTime};

/// Ports tried first (5500 like the usual Live Server), then any free one.
const PORTS: &[u16] = &[5500, 5501, 5502, 5503, 5504];
/// Folders the watcher skips: big, generated, or not served pages.
const SKIP: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    ".daedalus",
    "vendor",
    ".venv",
];
/// Watcher bounds, so a huge tree cannot stall it.
const WATCH_MAX_FILES: usize = 20_000;
const WATCH_EVERY: Duration = Duration::from_millis(400);
/// Largest file served (bigger ones get 413).
const MAX_FILE: u64 = 64 * 1024 * 1024;
/// The version endpoint polled by the injected script.
pub const LIVE_PATH: &str = "/__daedalus/live-edit";

/// State shared by the server threads and the app.
#[derive(Debug)]
struct Shared {
    /// Bumped on every change the browser should see.
    version: AtomicU64,
    /// The last version whose change needs a full reload (not CSS only).
    reload_at: AtomicU64,
    /// Unsaved editor text by canonical path, served instead of the file.
    overlay: RwLock<HashMap<PathBuf, Arc<str>>>,
}

impl Shared {
    fn new() -> Self {
        Self {
            version: AtomicU64::new(1),
            reload_at: AtomicU64::new(1),
            overlay: RwLock::new(HashMap::new()),
        }
    }

    /// Record a change; `css_only` changes are swapped in place.
    fn bump(&self, css_only: bool) {
        let v = self.version.fetch_add(1, Ordering::AcqRel) + 1;
        if !css_only {
            self.reload_at.fetch_max(v, Ordering::AcqRel);
        }
    }

    /// The overlay text for a canonical path, if the editor has one.
    fn unsaved(&self, file: &Path) -> Option<Arc<str>> {
        self.overlay
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(file)
            .cloned()
    }
}

fn is_css(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("css"))
}

/// A running server; dropping it stops it.
pub struct LiveEditServer {
    root: PathBuf,
    port: u16,
    stop: Arc<AtomicBool>,
    shared: Arc<Shared>,
}

impl LiveEditServer {
    /// Serve `root` (a folder) on 127.0.0.1.
    pub fn start(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::other(format!(
                "{} is not a folder",
                root.display()
            )));
        }
        let listener = PORTS
            .iter()
            .chain(std::iter::once(&0))
            .find_map(|&p| TcpListener::bind((Ipv4Addr::LOCALHOST, p)).ok())
            .ok_or_else(|| io::Error::other("no free port on 127.0.0.1"))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared::new());

        {
            let (root, stop, shared) = (root.clone(), stop.clone(), shared.clone());
            std::thread::Builder::new()
                .name("daedalus-live-watch".into())
                .spawn(move || watch(&root, &stop, &shared))?;
        }
        {
            let (root, stop, shared) = (root.clone(), stop.clone(), shared.clone());
            std::thread::Builder::new()
                .name("daedalus-live".into())
                .spawn(move || accept(listener, root, port, stop, shared))?;
        }
        Ok(Self {
            root,
            port,
            stop,
            shared,
        })
    }

    /// Show `text` (the editor's unsaved contents) for `file` instead of
    /// what is on disk; `None` goes back to the file (saved or closed).
    /// Files outside the root are ignored. Returns whether the browser was
    /// told about a change.
    pub fn set_unsaved(&self, file: &Path, text: Option<&str>) -> bool {
        let Ok(file) = file.canonicalize() else {
            return false;
        };
        if !file.starts_with(&self.root) {
            return false;
        }
        let mut overlay = self
            .shared
            .overlay
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let changed = match text {
            Some(t) if overlay.get(&file).is_some_and(|old| &**old == t) => false,
            Some(t) => {
                overlay.insert(file.clone(), Arc::from(t));
                true
            }
            None => overlay.remove(&file).is_some(),
        };
        drop(overlay);
        if changed {
            self.shared.bump(is_css(&file));
        }
        changed
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The browser URL for `file` (or the root for a folder / `None`), if
    /// it is under the root.
    pub fn url_for(&self, file: Option<&Path>) -> Option<String> {
        let base = format!("http://127.0.0.1:{}/", self.port);
        let Some(file) = file else {
            return Some(base);
        };
        let file = file.canonicalize().ok()?;
        let rel = file.strip_prefix(&self.root).ok()?;
        let mut url = base;
        let parts: Vec<String> = rel
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(encode(&s.to_string_lossy())),
                _ => None,
            })
            .collect();
        url.push_str(&parts.join("/"));
        if file.is_dir() && !url.ends_with('/') {
            url.push('/');
        }
        Some(url)
    }
}

impl Drop for LiveEditServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The folder Live Edit serves for a project, and the page it opens: the
/// project root when it has `index.html`, else the first of `public/`,
/// `src/`, `www/`, `docs/` that has one, else the root (folder listing).
pub fn web_root(project: &Path) -> PathBuf {
    if project.join("index.html").is_file() {
        return project.to_path_buf();
    }
    ["public", "src", "www", "docs"]
        .iter()
        .map(|d| project.join(d))
        .find(|d| d.join("index.html").is_file())
        .unwrap_or_else(|| project.to_path_buf())
}

// ---- threads ----------------------------------------------------------------

fn accept(
    listener: TcpListener,
    root: PathBuf,
    port: u16,
    stop: Arc<AtomicBool>,
    shared: Arc<Shared>,
) {
    let root = Arc::new(root);
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, peer)) => {
                let (root, shared) = (root.clone(), shared.clone());
                let _ = std::thread::Builder::new()
                    .name("daedalus-live-req".into())
                    .spawn(move || {
                        let _ = serve(stream, peer, &root, port, &shared);
                    });
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// Bump the version whenever the newest modification time or the file
/// count under `root` changes (a save, a new or deleted file). A change
/// that only touched a stylesheet is marked CSS-only.
fn watch(root: &Path, stop: &AtomicBool, shared: &Shared) {
    let mut last = snapshot(root);
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(WATCH_EVERY);
        let now = snapshot(root);
        if (now.0, now.1) != (last.0, last.1) {
            let css_only = now.1 == last.1 && now.2.as_deref().is_some_and(is_css);
            last = now;
            shared.bump(css_only);
        }
    }
}

/// Newest modification time, file count, and the newest file.
fn snapshot(root: &Path) -> (SystemTime, usize, Option<PathBuf>) {
    let mut newest = SystemTime::UNIX_EPOCH;
    let mut newest_file = None;
    let mut count = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            if count >= WATCH_MAX_FILES {
                return (newest, count, newest_file);
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !SKIP.iter().any(|s| e.file_name() == *s) {
                    stack.push(e.path());
                }
                continue;
            }
            count += 1;
            if let Ok(m) = e.metadata().and_then(|m| m.modified())
                && m > newest
            {
                newest = m;
                newest_file = Some(e.path());
            }
        }
    }
    (newest, count, newest_file)
}

// ---- one request -------------------------------------------------------------

fn serve(
    stream: TcpStream,
    peer: SocketAddr,
    root: &Path,
    port: u16,
    shared: &Shared,
) -> io::Result<()> {
    if !peer.ip().is_loopback() {
        return Ok(());
    }
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.by_ref().take(8192).read_line(&mut request_line)?;
    let mut host = String::new();
    for _ in 0..100 {
        let mut line = String::new();
        if reader.by_ref().take(8192).read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("host")
        {
            host = v.trim().to_ascii_lowercase();
        }
    }
    let mut out = stream;
    let mut parts = request_line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let head = method == "HEAD";
    if method != "GET" && !head {
        return respond(&mut out, 405, "text/plain", b"Method not allowed", head);
    }
    if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        return respond(&mut out, 403, "text/plain", b"Forbidden host", head);
    }
    let path = target.split(['?', '#']).next().unwrap_or("/");
    if path == LIVE_PATH {
        let v = format!(
            "{} {}",
            shared.version.load(Ordering::Acquire),
            shared.reload_at.load(Ordering::Acquire)
        );
        return respond(&mut out, 200, "text/plain", v.as_bytes(), head);
    }
    let Some(file) = resolve(root, path) else {
        return respond(&mut out, 404, "text/plain", b"Not found", head);
    };
    if file.is_dir() {
        // `/dir` -> `/dir/` so relative links in its index resolve.
        if !path.ends_with('/') {
            let loc = format!("{path}/");
            let msg = format!(
                "HTTP/1.1 301 Moved Permanently\r\nLocation: {loc}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            return out.write_all(msg.as_bytes());
        }
        let index = file.join("index.html");
        if index.is_file() {
            return send_file(&mut out, &index, shared, head);
        }
        let page = listing(root, &file, shared);
        return respond(
            &mut out,
            200,
            "text/html; charset=utf-8",
            page.as_bytes(),
            head,
        );
    }
    send_file(&mut out, &file, shared, head)
}

/// The file under `root` for a URL path, or `None` when it leaves the root,
/// is not a regular file/folder, or is malformed.
pub fn resolve(root: &Path, url_path: &str) -> Option<PathBuf> {
    let decoded = decode(url_path)?;
    let mut p = root.to_path_buf();
    for seg in decoded.split('/').filter(|s| !s.is_empty() && *s != ".") {
        if seg == ".." || seg.contains('\\') || seg.contains('\0') {
            return None;
        }
        p.push(seg);
    }
    let real = p.canonicalize().ok()?;
    if !real.starts_with(root) {
        return None;
    }
    let meta = std::fs::metadata(&real).ok()?;
    (meta.is_file() || meta.is_dir()).then_some(real)
}

fn send_file(out: &mut TcpStream, file: &Path, shared: &Shared, head: bool) -> io::Result<()> {
    let mime = mime_of(file);
    let body: Cow<'_, [u8]> = match shared.unsaved(file) {
        Some(text) => Cow::Owned(text.as_bytes().to_vec()),
        None => {
            if std::fs::metadata(file)?.len() > MAX_FILE {
                return respond(out, 413, "text/plain", b"File too large", head);
            }
            Cow::Owned(std::fs::read(file)?)
        }
    };
    if mime.starts_with("text/html") {
        let html = inject(
            &String::from_utf8_lossy(&body),
            shared.version.load(Ordering::Acquire),
        );
        return respond(out, 200, mime, html.as_bytes(), head);
    }
    respond(out, 200, mime, &body, head)
}

fn respond(out: &mut TcpStream, code: u16, mime: &str, body: &[u8], head: bool) -> io::Result<()> {
    let reason = match code {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Error",
    };
    let header = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    out.write_all(header.as_bytes())?;
    if !head {
        out.write_all(body)?;
    }
    out.flush()
}

/// The Live Edit script, before `</body>` (or at the end): reload when a
/// non-CSS change arrived since `version`, else swap same-origin
/// stylesheets (the new `<link>` loads before the old one is removed, so
/// the page does not flash unstyled).
fn inject(html: &str, version: u64) -> String {
    let script = format!(
        "<script>/* Daedalus Live Edit */(()=>{{let v={version};const swap=n=>\
         document.querySelectorAll('link[rel~=\"stylesheet\"]').forEach(l=>{{const u=new URL(l.href);\
         if(u.origin!==location.origin)return;u.searchParams.set('__dle',n);const c=l.cloneNode();\
         c.href=u.href;c.onload=()=>l.remove();l.after(c)}});setInterval(()=>\
         fetch('{LIVE_PATH}',{{cache:'no-store'}}).then(r=>r.text()).then(t=>{{\
         const[n,r]=t.split(' ').map(Number);if(!(n>v))return;if(r>v)location.reload();\
         else{{swap(n);v=n}}}}).catch(()=>{{}}),300)}})();</script>"
    );
    match html.to_ascii_lowercase().rfind("</body>") {
        Some(i) => format!("{}{script}{}", &html[..i], &html[i..]),
        None => format!("{html}{script}"),
    }
}

fn listing(root: &Path, dir: &Path, shared: &Shared) -> String {
    let rel = dir.strip_prefix(root).unwrap_or(Path::new(""));
    let title = format!("/{}", rel.to_string_lossy());
    let mut names: Vec<(bool, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            (
                e.path().is_dir(),
                e.file_name().to_string_lossy().into_owned(),
            )
        })
        .filter(|(_, n)| !n.starts_with('.'))
        .collect();
    names.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut body = format!(
        "<!doctype html><meta charset=utf-8><title>{t}</title>\
         <style>body{{font:14px system-ui;margin:2rem}}a{{display:block;padding:2px 0}}</style><h3>{t}</h3>",
        t = escape(&title)
    );
    if !rel.as_os_str().is_empty() {
        body.push_str("<a href=\"../\">../</a>");
    }
    for (is_dir, n) in names {
        let slash = if is_dir { "/" } else { "" };
        body.push_str(&format!(
            "<a href=\"{}{slash}\">{}{slash}</a>",
            encode(&n),
            escape(&n)
        ));
    }
    inject(&body, shared.version.load(Ordering::Acquire))
}

fn mime_of(file: &Path) -> &'static str {
    let ext = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" | "cjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "xml" => "application/xml",
        "txt" | "md" | "csv" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Percent-decode a URL path; `None` for bad escapes or non-UTF-8.
fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Percent-encode one path segment.
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(port: u16, path: &str, host: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn serves_files_injects_reload_and_stays_in_root() {
        let dir = std::env::temp_dir().join(format!("daedalus-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("site/a b")).unwrap();
        std::fs::write(dir.join("site/index.html"), "<html><body>hi</body></html>").unwrap();
        std::fs::write(dir.join("site/a b/x.css"), "p{}").unwrap();
        std::fs::write(dir.join("secret.txt"), "no").unwrap();
        let srv = LiveEditServer::start(&dir.join("site")).unwrap();
        let port = srv.port();
        let host = format!("127.0.0.1:{port}");

        let page = get(port, "/", &host);
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("hi") && page.contains(LIVE_PATH));
        assert!(page.find(LIVE_PATH).unwrap() < page.find("</body>").unwrap());
        assert!(get(port, "/a%20b/x.css", &host).contains("text/css"));
        assert!(get(port, "/../secret.txt", &host).starts_with("HTTP/1.1 404"));
        assert!(get(port, "/a%20b/..%2F..%2Fsecret.txt", &host).starts_with("HTTP/1.1 404"));
        assert!(get(port, "/", "evil.example:80").starts_with("HTTP/1.1 403"));
        assert!(get(port, "/a%20b", &host).starts_with("HTTP/1.1 301"));

        let v1 = get(port, LIVE_PATH, &host);
        std::thread::sleep(Duration::from_millis(1100));
        std::fs::write(dir.join("site/new.js"), "1").unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        let v2 = get(port, LIVE_PATH, &host);
        assert_ne!(v1.rsplit("\r\n\r\n").next(), v2.rsplit("\r\n\r\n").next());

        assert_eq!(
            srv.url_for(Some(&dir.join("site/a b/x.css"))).unwrap(),
            format!("http://127.0.0.1:{port}/a%20b/x.css")
        );
        assert!(srv.url_for(Some(&dir.join("secret.txt"))).is_none());
        drop(srv);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `"<version> <reload>"` from the version endpoint.
    fn versions(port: u16) -> (u64, u64) {
        let r = get(port, LIVE_PATH, &format!("127.0.0.1:{port}"));
        let body = r.rsplit("\r\n\r\n").next().unwrap();
        let (v, at) = body.split_once(' ').unwrap();
        (v.parse().unwrap(), at.parse().unwrap())
    }

    #[test]
    fn unsaved_text_is_served_and_css_edits_swap_without_reload() {
        let dir = std::env::temp_dir().join(format!("daedalus-live-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<body>saved</body>").unwrap();
        std::fs::write(dir.join("site.css"), "p{color:red}").unwrap();
        let srv = LiveEditServer::start(&dir).unwrap();
        let port = srv.port();
        let host = format!("127.0.0.1:{port}");

        // CSS typed in the editor: served at once, no reload asked.
        let (v0, r0) = versions(port);
        assert!(srv.set_unsaved(&dir.join("site.css"), Some("p{color:blue}")));
        assert!(!srv.set_unsaved(&dir.join("site.css"), Some("p{color:blue}")));
        assert!(get(port, "/site.css", &host).ends_with("p{color:blue}"));
        let (v1, r1) = versions(port);
        assert!(v1 > v0);
        assert_eq!(r1, r0, "a CSS-only change must not reload");

        // HTML typed in the editor: served with the script, reload asked.
        assert!(srv.set_unsaved(&dir.join("index.html"), Some("<body>typed</body>")));
        let page = get(port, "/", &host);
        assert!(page.contains("typed") && page.contains("Daedalus Live Edit"));
        let (v2, r2) = versions(port);
        assert!(v2 > v1 && r2 == v2);

        // Saved or closed: back to the disk.
        assert!(srv.set_unsaved(&dir.join("site.css"), None));
        assert!(get(port, "/site.css", &host).ends_with("p{color:red}"));
        assert!(!srv.set_unsaved(&std::env::temp_dir().join("elsewhere.css"), Some("x")));
        drop(srv);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn web_root_prefers_an_index() {
        let dir = std::env::temp_dir().join(format!("daedalus-live-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("public")).unwrap();
        assert_eq!(web_root(&dir), dir);
        std::fs::write(dir.join("public/index.html"), "").unwrap();
        assert_eq!(web_root(&dir), dir.join("public"));
        std::fs::write(dir.join("index.html"), "").unwrap();
        assert_eq!(web_root(&dir), dir);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
