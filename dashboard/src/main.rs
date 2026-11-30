//! dhmis-dash: one small program that serves the DHMIS dashboard.
//!
//! - every engagement tab gets its own Claude terminal (a real PTY running `claude`), kept alive when no
//!   browser is connected, replayed to every screen that connects (PC and phone see the same session);
//! - .worker/events.jsonl (written by agent/delegate.py) is tailed and pushed live, so the page can draw a card per
//!   worker run on that engagement's canvas.
//!
//! - every engagement tab has a Files panel: browse engagements/<name>/ and edit its text files in the page.
//!
//! Plain HTTP, no login yet: it listens on 127.0.0.1 unless you pass --host.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, State};
use axum::http::{header, HeaderMap, Request, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use std::hash::{Hash, Hasher};
use axum::{Json, Router};
use bytes::Bytes;
use clap::Parser;
use futures_util::{SinkExt, StreamExt};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use rust_embed::RustEmbed;
use serde::Deserialize;
use tokio::sync::broadcast;

/// The tab that is not tied to an engagement (events with eng "unassigned").
const GENERAL: &str = "general";
const SCROLLBACK: usize = 2 * 1024 * 1024; // bytes of terminal output kept per tab, replayed on connect
const EVENT_HISTORY: usize = 50_000; // event lines kept in memory, replayed on connect
const EVENT_HISTORY_BYTES: usize = 32 * 1024 * 1024; // ... and at most this many bytes of them
const EVENT_TAIL_START: u64 = 64 * 1024 * 1024; // at startup, read only the end of a big events file

#[derive(RustEmbed)]
#[folder = "web/dist/"]
struct Assets;

#[derive(Parser, Debug)]
#[command(version, about = "DHMIS dashboard: Claude's terminal and every worker, live, per engagement")]
struct Args {
    /// Address to listen on. 127.0.0.1 = this machine only. Use your NetBird IP (or 0.0.0.0 = every network) to
    /// reach it from other devices. There is NO login yet: anyone who can reach it gets a shell.
    #[arg(long, default_value = "127.0.0.1")]
    host: IpAddr,
    /// Port to listen on.
    #[arg(long, default_value_t = 8765)]
    port: u16,
    /// The DHMIS folder (the one with agent/delegate.py). Default: found from the current folder upwards.
    #[arg(long)]
    root: Option<PathBuf>,
    /// The program each tab runs.
    #[arg(long, default_value = "claude")]
    cmd: String,
}

struct Session {
    writer: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    child: Mutex<Box<dyn portable_pty::Child + Send + Sync>>,
    scrollback: Mutex<VecDeque<u8>>,
    tx: broadcast::Sender<Bytes>,
    alive: AtomicBool,
}

struct AppState {
    root: PathBuf,
    cmd: String,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    events_tx: broadcast::Sender<(u64, String)>,
    /// (sequence number, line with "seq" added): every client skips what it has seen and asks for gaps again.
    events: Mutex<EventLog>,
}

#[derive(Default)]
struct EventLog {
    lines: VecDeque<(u64, String)>,
    bytes: usize,
    next: u64,
}

impl EventLog {
    /// Add one JSON object line; returns it numbered. None for a line that isn't a JSON object.
    fn push(&mut self, line: &str) -> Option<(u64, String)> {
        let body = line.trim().strip_prefix('{')?;
        self.next += 1;
        let seq = self.next;
        let numbered = if body.trim_start().starts_with('}') {
            format!("{{\"seq\":{seq}}}")
        } else {
            format!("{{\"seq\":{seq},{body}")
        };
        self.bytes += numbered.len();
        self.lines.push_back((seq, numbered.clone()));
        while self.lines.len() > EVENT_HISTORY || (self.bytes > EVENT_HISTORY_BYTES && self.lines.len() > 1) {
            if let Some((_, old)) = self.lines.pop_front() {
                self.bytes -= old.len();
            }
        }
        Some((seq, numbered))
    }

    /// Every kept line after seq.
    fn after(&self, seq: u64) -> Vec<(u64, String)> {
        self.lines.iter().filter(|(s, _)| *s > seq).cloned().collect()
    }
}

type Shared = Arc<AppState>;

#[tokio::main]
async fn main() {
    let args = Args::parse();
    let root = match args.root.clone().or_else(find_root) {
        Some(r) => r.canonicalize().unwrap_or(r),
        None => {
            eprintln!("Can't find the DHMIS folder (agent/delegate.py). Run this inside it, or pass --root <folder>.");
            std::process::exit(2);
        }
    };
    let (events_tx, _) = broadcast::channel(4096);
    let state = Arc::new(AppState {
        root: root.clone(),
        cmd: args.cmd.clone(),
        sessions: Mutex::new(HashMap::new()),
        events_tx,
        events: Mutex::new(EventLog::default()),
    });
    {
        let st = state.clone();
        std::thread::spawn(move || tail_events(st));
    }

    let app = Router::new()
        .route("/api/tabs", get(api_tabs))
        .route("/api/prompt/{run}", get(api_prompt))
        .route("/api/files/{tab}", get(api_files))
        .route("/api/file/{tab}", get(api_file_read).put(api_file_write).layer(DefaultBodyLimit::max(SAVE_BODY_MAX)))
        .route("/ws/events", get(ws_events))
        .route("/ws/term/{tab}", get(ws_term))
        .fallback(static_file)
        .layer(middleware::from_fn(guard_origin))
        .with_state(state.clone());

    let addr = SocketAddr::new(args.host, args.port);
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Can't listen on {addr}: {e}");
            std::process::exit(1);
        }
    };
    println!("DHMIS dashboard: http://{addr}   (project: {})", root.display());
    if !args.host.is_loopback() {
        eprintln!();
        eprintln!("  WARNING: listening on {} with NO LOGIN.", args.host);
        eprintln!("  Anyone who can reach this address gets a Claude terminal on this machine.");
        if args.host.is_unspecified() {
            eprintln!("  0.0.0.0 means EVERY network this machine is on, not only NetBird; --host <netbird ip> is safer.");
        }
        eprintln!();
    }
    // Ctrl-C / SIGTERM: stop every Claude we started, then exit (open websockets would keep a graceful stop waiting).
    let st = state.clone();
    tokio::spawn(async move {
        shutdown_signal().await;
        for s in st.sessions.lock().unwrap().values() {
            let _ = s.child.lock().unwrap().kill();
        }
        println!("stopped");
        std::process::exit(0);
    });
    axum::serve(listener, app).await.ok();
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {} }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// No login yet, so at least stop other web pages from driving the terminal:
/// - Host must be an IP address or localhost (blocks DNS-rebinding: a site whose name points at this machine);
/// - a browser request that carries an Origin must come from this page itself (blocks any other open tab from
///   opening a websocket to 127.0.0.1 and typing into Claude).
async fn guard_origin(headers: HeaderMap, req: Request<axum::body::Body>, next: Next) -> Response {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    if !host_ok(host) {
        return (StatusCode::FORBIDDEN, "open the dashboard by IP address or localhost").into_response();
    }
    if let Some(origin) = headers.get(header::ORIGIN) {
        let origin = origin.to_str().unwrap_or("");
        if origin != format!("http://{host}") && origin != format!("https://{host}") {
            return (StatusCode::FORBIDDEN, "cross-site request refused").into_response();
        }
    }
    next.run(req).await
}

fn host_ok(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or("") // [::1]:8765
    } else {
        host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host)
    };
    name.eq_ignore_ascii_case("localhost") || name.parse::<IpAddr>().is_ok()
}

/// The DHMIS folder: the first folder from the current one upwards that has agent/delegate.py.
fn find_root() -> Option<PathBuf> {
    let mut d = std::env::current_dir().ok()?;
    loop {
        if d.join("agent").join("delegate.py").is_file() {
            return Some(d);
        }
        if !d.pop() {
            return None;
        }
    }
}

/// Engagement folders, the way .claude/hooks/_scope.py lists them (no _TEMPLATE, nothing starting with . or _).
fn engagements(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(root.join("engagements"))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                // a real folder only: a symlinked engagement could point anywhere on the machine
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| !n.starts_with('_') && !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn valid_tab(root: &Path, tab: &str) -> bool {
    tab == GENERAL || engagements(root).iter().any(|e| e == tab)
}

async fn api_tabs(State(st): State<Shared>) -> Json<serde_json::Value> {
    let sessions = st.sessions.lock().unwrap();
    let mut tabs = vec![serde_json::json!({"id": GENERAL, "name": "general", "engagement": false,
        "running": sessions.get(GENERAL).map(|s| s.alive.load(Ordering::Relaxed)).unwrap_or(false)})];
    for e in engagements(&st.root) {
        let running = sessions.get(&e).map(|s| s.alive.load(Ordering::Relaxed)).unwrap_or(false);
        tabs.push(serde_json::json!({"id": e, "name": e, "engagement": true, "running": running}));
    }
    Json(serde_json::json!({"tabs": tabs, "cmd": st.cmd}))
}

/// The full prompt a worker got (.worker/run-<id>.prompt.md). Run ids are 8 hex characters, nothing else.
async fn api_prompt(State(st): State<Shared>, UrlPath(run): UrlPath<String>) -> Response {
    if run.len() != 8 || !run.chars().all(|c| c.is_ascii_hexdigit()) {
        return (StatusCode::BAD_REQUEST, "bad run id").into_response();
    }
    match std::fs::read_to_string(st.root.join(".worker").join(format!("run-{run}.prompt.md"))) {
        Ok(t) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], t).into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "no prompt saved for this run").into_response(),
    }
}

async fn static_file(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let (file, name) = match Assets::get(path) {
        Some(f) => (f, path),
        None => match Assets::get("index.html") {
            Some(f) => (f, "index.html"),
            None => return (StatusCode::NOT_FOUND, "page not built: run build.sh").into_response(),
        },
    };
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    ([(header::CONTENT_TYPE, mime.as_ref().to_string())], file.data.into_owned()).into_response()
}

// --- Files: browse and edit engagements/<name>/ ---------------------------------------------------

const MAX_EDIT: u64 = 5 * 1024 * 1024; // bigger files are listed but not opened in the editor
/// A save's request body: the text as JSON, where one control character takes 6 bytes when escaped, plus the rest.
const SAVE_BODY_MAX: usize = MAX_EDIT as usize * 6 + 64 * 1024;
const MAX_LIST: usize = 5000; // entries listed per engagement (scans/ can grow large)

/// The engagement's folder (canonical), or None for "general" / an unknown tab.
fn eng_dir(root: &Path, tab: &str) -> Option<PathBuf> {
    if tab == GENERAL || !engagements(root).iter().any(|e| e == tab) {
        return None;
    }
    root.join("engagements").join(tab).canonicalize().ok()
}

/// A path the page sent, made safe: only plain names (no "..", no absolute path, no drive), and after resolving
/// symlinks it must still be inside the engagement folder. Works for files that don't exist yet (new file).
fn safe_path(base: &Path, rel: &str) -> Result<PathBuf, &'static str> {
    let rel_path = Path::new(rel);
    if rel.is_empty() || rel_path.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err("bad path");
    }
    let full = base.join(rel_path);
    // Canonicalize the nearest part that exists, then check it is still inside the folder.
    let mut existing = full.as_path();
    while !existing.exists() {
        existing = existing.parent().ok_or("bad path")?;
    }
    let real = existing.canonicalize().map_err(|_| "bad path")?;
    if !real.starts_with(base) {
        return Err("outside the engagement folder");
    }
    if existing == full.as_path() {
        Ok(real)
    } else {
        Ok(real.join(full.strip_prefix(existing).map_err(|_| "bad path")?))
    }
}

fn hash_of(bytes: &[u8]) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn err(code: StatusCode, msg: &str) -> Response {
    (code, Json(serde_json::json!({"error": msg}))).into_response()
}

/// Every file and folder in the engagement (symlinks are listed but never followed or opened).
async fn api_files(State(st): State<Shared>, UrlPath(tab): UrlPath<String>) -> Response {
    let Some(base) = eng_dir(&st.root, &tab) else { return err(StatusCode::NOT_FOUND, "no such engagement") };
    let mut out = Vec::new();
    let mut stack = vec![base.clone()];
    let mut cut = false;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.filter_map(|e| e.ok()) {
            if out.len() >= MAX_LIST {
                cut = true;
                break;
            }
            let Ok(meta) = e.path().symlink_metadata() else { continue };
            let rel = e.path().strip_prefix(&base).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            let kind = if meta.file_type().is_symlink() { "link" } else if meta.is_dir() { "dir" } else { "file" };
            if kind == "dir" {
                stack.push(e.path());
            }
            out.push(serde_json::json!({"path": rel, "kind": kind, "size": meta.len()}));
        }
    }
    Json(serde_json::json!({"files": out, "cut": cut})).into_response()
}

#[derive(Deserialize)]
struct FileQuery {
    path: String,
}

/// One file as text, with a hash of its content (sent back on save to catch edits made meanwhile, e.g. by Claude).
async fn api_file_read(State(st): State<Shared>, UrlPath(tab): UrlPath<String>, Query(q): Query<FileQuery>) -> Response {
    let Some(base) = eng_dir(&st.root, &tab) else { return err(StatusCode::NOT_FOUND, "no such engagement") };
    let p = match safe_path(&base, &q.path) { Ok(p) => p, Err(e) => return err(StatusCode::BAD_REQUEST, e) };
    let meta = match std::fs::metadata(&p) { Ok(m) if m.is_file() => m, _ => return err(StatusCode::NOT_FOUND, "no such file") };
    if meta.len() > MAX_EDIT {
        return Json(serde_json::json!({"editable": false, "why": "too big to edit here", "size": meta.len()})).into_response();
    }
    let bytes = match std::fs::read(&p) { Ok(b) => b, Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()) };
    let hash = hash_of(&bytes);
    if bytes.contains(&0) {
        return Json(serde_json::json!({"editable": false, "why": "binary file", "size": meta.len(), "hash": hash})).into_response();
    }
    match String::from_utf8(bytes) {
        Ok(text) => Json(serde_json::json!({"editable": true, "text": text, "hash": hash, "size": meta.len()})).into_response(),
        Err(_) => Json(serde_json::json!({"editable": false, "why": "not UTF-8 text", "size": meta.len(), "hash": hash})).into_response(),
    }
}

#[derive(Deserialize)]
struct SaveBody {
    path: String,
    text: String,
    /// Hash of the content the editor started from; None = a new file (refused if it already exists).
    base: Option<String>,
    /// true = save even if the file changed on disk since it was opened.
    #[serde(default)]
    force: bool,
}

/// Why a save was refused.
#[derive(Debug, PartialEq)]
enum SaveErr {
    /// Changed on disk since the editor opened it: the text and hash on disk now.
    Changed { text: String, hash: String },
    /// A new file, but one with that name already exists.
    Exists,
    /// It was open in the editor, but has been deleted on disk since.
    Deleted,
    Io(String),
}

/// One save at a time: the check against the hash and the swap must not interleave with another save.
static SAVE_LOCK: Mutex<()> = Mutex::new(());
static SAVE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Save text to p, refusing if the file is not what the editor started from (base = its hash; None = a new file),
/// unless force. Returns the new hash.
fn save_file(p: &Path, text: &str, base: Option<&str>, force: bool) -> Result<String, SaveErr> {
    let _one_at_a_time = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let current = match std::fs::read(p) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(SaveErr::Io(format!("can't read the file on disk: {e}"))),
    };
    if !force {
        match (&current, base) {
            (Some(cur), Some(h)) if hash_of(cur) != h => {
                return Err(SaveErr::Changed { text: String::from_utf8_lossy(cur).to_string(), hash: hash_of(cur) })
            }
            (Some(_), None) => return Err(SaveErr::Exists),
            (None, Some(_)) => return Err(SaveErr::Deleted),
            _ => {}
        }
    }
    let dir = p.parent().ok_or_else(|| SaveErr::Io("bad path".into()))?;
    std::fs::create_dir_all(dir).map_err(|e| SaveErr::Io(format!("can't make the folder: {e}")))?;
    // Write next to it under a name no other save uses, created owner-only (nothing readable by others even for a
    // moment), then give it the old file's permissions (a 0600 file in loot/ stays 0600) and swap it in one step.
    // A new file stays owner-only.
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.{}-{seq}.dhmis-save", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        if let Ok(m) = std::fs::metadata(p) {
            std::fs::set_permissions(&tmp, m.permissions())?;
        }
        std::fs::rename(&tmp, p)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(SaveErr::Io(format!("can't save: {e}")));
    }
    Ok(hash_of(text.as_bytes()))
}

async fn api_file_write(State(st): State<Shared>, UrlPath(tab): UrlPath<String>, Json(b): Json<SaveBody>) -> Response {
    let Some(base) = eng_dir(&st.root, &tab) else { return err(StatusCode::NOT_FOUND, "no such engagement") };
    let p = match safe_path(&base, &b.path) { Ok(p) => p, Err(e) => return err(StatusCode::BAD_REQUEST, e) };
    if p.is_dir() {
        return err(StatusCode::BAD_REQUEST, "that is a folder");
    }
    if b.text.len() as u64 > MAX_EDIT {
        return err(StatusCode::PAYLOAD_TOO_LARGE, "too big to save here (the editor's limit is 5 MiB)");
    }
    match save_file(&p, &b.text, b.base.as_deref(), b.force) {
        Ok(hash) => Json(serde_json::json!({"ok": true, "hash": hash})).into_response(),
        Err(SaveErr::Changed { text, hash }) => (StatusCode::CONFLICT, Json(serde_json::json!({
            "error": "changed on disk since you opened it", "text": text, "hash": hash}))).into_response(),
        Err(SaveErr::Exists) => err(StatusCode::CONFLICT, "a file with that name already exists"),
        Err(SaveErr::Deleted) => (StatusCode::CONFLICT, Json(serde_json::json!({
            "error": "deleted on disk since you opened it", "deleted": true, "text": "", "hash": null}))).into_response(),
        Err(SaveErr::Io(e)) => err(StatusCode::INTERNAL_SERVER_ERROR, &e),
    }
}

// --- Events: tail .worker/events.jsonl ------------------------------------------------------------

fn tail_events(st: Shared) {
    let path = st.root.join(".worker").join("events.jsonl");
    let mut offset: u64 = 0;
    let mut rest = String::new();
    let mut first = true;
    let mut skip_partial = false;
    loop {
        if let Ok(mut f) = std::fs::File::open(&path) {
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            if first {
                first = false;
                if len > EVENT_TAIL_START {
                    offset = len - EVENT_TAIL_START; // a huge old log: only its end matters for the page
                    skip_partial = true;
                }
            }
            if len < offset {
                offset = 0; // the file was cleared: start again
                rest.clear();
            }
            if len > offset && f.seek(SeekFrom::Start(offset)).is_ok() {
                let mut buf = Vec::new();
                if f.read_to_end(&mut buf).is_ok() {
                    offset += buf.len() as u64;
                    rest.push_str(&String::from_utf8_lossy(&buf));
                    while let Some(i) = rest.find('\n') {
                        let line: String = rest.drain(..=i).collect();
                        if skip_partial {
                            skip_partial = false; // started mid-file: the first piece is half a line
                            continue;
                        }
                        let line = line.trim();
                        if line.is_empty() || !matches!(serde_json::from_str::<serde_json::Value>(line), Ok(serde_json::Value::Object(_))) {
                            continue; // half-written or broken line: skip it
                        }
                        let numbered = st.events.lock().unwrap().push(line);
                        if let Some(ev) = numbered {
                            let _ = st.events_tx.send(ev);
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

async fn ws_events(ws: WebSocketUpgrade, State(st): State<Shared>) -> Response {
    ws.on_upgrade(move |socket| events_socket(socket, st))
}

async fn events_socket(mut socket: WebSocket, st: Shared) {
    // Subscribe first, then send the history: nothing falls in between. Every line carries its "seq", and
    // `last` skips what was already sent; if this client falls behind (Lagged), the gap comes from the history.
    let mut rx = st.events_tx.subscribe();
    let mut last = 0u64;
    let history = st.events.lock().unwrap().after(0);
    for chunk in history.chunks(500) {
        last = chunk.last().map(|(s, _)| *s).unwrap_or(last);
        let text: Vec<&str> = chunk.iter().map(|(_, l)| l.as_str()).collect();
        if socket.send(Message::Text(text.join("\n").into())).await.is_err() {
            return;
        }
    }
    loop {
        tokio::select! {
            ev = rx.recv() => match ev {
                Ok((seq, line)) => {
                    if seq <= last { continue; }
                    last = seq;
                    if socket.send(Message::Text(line.into())).await.is_err() { return; }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let missed = st.events.lock().unwrap().after(last);
                    for chunk in missed.chunks(500) {
                        last = chunk.last().map(|(s, _)| *s).unwrap_or(last);
                        let text: Vec<&str> = chunk.iter().map(|(_, l)| l.as_str()).collect();
                        if socket.send(Message::Text(text.join("\n").into())).await.is_err() { return; }
                    }
                }
                Err(_) => return,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                _ => {}
            },
        }
    }
}

// --- Terminals: one PTY per tab -------------------------------------------------------------------

fn spawn_session(st: &AppState, tab: &str) -> Result<Arc<Session>, String> {
    let pty = native_pty_system();
    let pair = pty
        .openpty(PtySize { rows: 40, cols: 120, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| format!("can't open a terminal: {e}"))?;
    let mut cmd = CommandBuilder::new(&st.cmd);
    cmd.cwd(&st.root);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    if tab != GENERAL {
        cmd.env("DHMIS_ENGAGEMENT", tab); // delegate.py tags every event with it; session_start.py reports it
    } else {
        cmd.env_remove("DHMIS_ENGAGEMENT");
    }
    let child = pair.slave.spawn_command(cmd).map_err(|e| format!("can't start '{}': {e}", st.cmd))?;
    drop(pair.slave);
    let reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
    let (tx, _) = broadcast::channel(1024);
    let s = Arc::new(Session {
        writer: Mutex::new(writer),
        master: Mutex::new(pair.master),
        child: Mutex::new(child),
        scrollback: Mutex::new(VecDeque::new()),
        tx,
        alive: AtomicBool::new(true),
    });
    let s2 = s.clone();
    std::thread::spawn(move || pump_output(s2, reader));
    Ok(s)
}

/// Terminal output -> scrollback + every connected screen. Ends when the program exits.
fn pump_output(s: Arc<Session>, mut reader: Box<dyn Read + Send>) {
    let mut buf = [0u8; 16 * 1024];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let data = Bytes::copy_from_slice(&buf[..n]);
                {
                    let mut sb = s.scrollback.lock().unwrap();
                    sb.extend(&buf[..n]);
                    let over = sb.len().saturating_sub(SCROLLBACK);
                    sb.drain(..over);
                }
                let _ = s.tx.send(data);
            }
        }
    }
    s.alive.store(false, Ordering::Relaxed);
    let _ = s.child.lock().unwrap().wait();
    let note = Bytes::from_static(b"\r\n\x1b[33m[program ended: press Restart]\x1b[0m\r\n");
    s.scrollback.lock().unwrap().extend(note.iter());
    let _ = s.tx.send(note);
}

/// The tab's session: started the first time someone opens the tab (or after Restart), kept alive afterwards.
fn get_session(st: &AppState, tab: &str, restart: bool) -> Result<Arc<Session>, String> {
    let mut sessions = st.sessions.lock().unwrap();
    if let Some(s) = sessions.get(tab) {
        if !restart {
            return Ok(s.clone());
        }
        let _ = s.child.lock().unwrap().kill();
    }
    let s = spawn_session(st, tab)?;
    if let Some(old) = sessions.insert(tab.to_string(), s.clone()) {
        let _ = old.tx.send(Bytes::new()); // tell the other screens on this tab to switch
    }
    Ok(s)
}

#[derive(Deserialize)]
#[serde(tag = "t")]
enum ClientMsg {
    #[serde(rename = "in")]
    Input { d: String },
    #[serde(rename = "resize")]
    Resize { cols: u16, rows: u16 },
    #[serde(rename = "restart")]
    Restart,
}

async fn ws_term(ws: WebSocketUpgrade, State(st): State<Shared>, UrlPath(tab): UrlPath<String>) -> Response {
    if !valid_tab(&st.root, &tab) {
        return (StatusCode::NOT_FOUND, "no such tab").into_response();
    }
    ws.on_upgrade(move |socket| term_socket(socket, st, tab))
}

async fn term_socket(socket: WebSocket, st: Shared, tab: String) {
    let (mut tx_ws, mut rx_ws) = socket.split();
    let mut session = match get_session(&st, &tab, false) {
        Ok(s) => s,
        Err(e) => {
            let _ = tx_ws.send(Message::Text(serde_json::json!({"t": "error", "msg": e}).to_string().into())).await;
            return;
        }
    };
    'outer: loop {
        // Replay what this tab printed so far, then follow it live.
        let mut rx = session.tx.subscribe();
        let past: Vec<u8> = session.scrollback.lock().unwrap().iter().copied().collect();
        if tx_ws.send(Message::Text(r#"{"t":"reset"}"#.into())).await.is_err() {
            break;
        }
        if !past.is_empty() && tx_ws.send(Message::Binary(past.into())).await.is_err() {
            break;
        }
        loop {
            tokio::select! {
                out = rx.recv() => match out {
                    // An empty chunk = this session was replaced (Restart from another screen): follow the new one.
                    Ok(b) if b.is_empty() => {
                        if let Ok(s) = get_session(&st, &tab, false) { session = s; }
                        continue 'outer;
                    }
                    Ok(b) => if tx_ws.send(Message::Binary(b)).await.is_err() { break 'outer; },
                    // Too slow (a phone on a bad link): output was dropped, so redraw from the scrollback.
                    Err(broadcast::error::RecvError::Lagged(_)) => continue 'outer,
                    Err(_) => {}
                },
                msg = rx_ws.next() => {
                    let text = match msg {
                        Some(Ok(Message::Text(t))) => t.to_string(),
                        Some(Ok(Message::Binary(b))) => String::from_utf8_lossy(&b).to_string(),
                        Some(Ok(_)) => continue,
                        _ => break 'outer,
                    };
                    match serde_json::from_str::<ClientMsg>(&text) {
                        Ok(ClientMsg::Input { d }) => {
                            let mut w = session.writer.lock().unwrap();
                            let _ = w.write_all(d.as_bytes());
                            let _ = w.flush();
                        }
                        Ok(ClientMsg::Resize { cols, rows }) if cols > 0 && rows > 0 => {
                            // One terminal, several screens: the last screen that resized (or typed) sets the size.
                            let _ = session.master.lock().unwrap().resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
                        }
                        Ok(ClientMsg::Restart) => {
                            match get_session(&st, &tab, true) {
                                Ok(s) => { session = s; continue 'outer; }
                                Err(e) => {
                                    let _ = tx_ws.send(Message::Text(serde_json::json!({"t": "error", "msg": e}).to_string().into())).await;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dhmis-dash-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn leftovers(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".dhmis-save")).collect()
    }

    #[test]
    fn save_normal_and_stale() {
        let d = tmpdir("stale");
        let p = d.join("note.md");
        std::fs::write(&p, "one").unwrap();
        let h = save_file(&p, "two", Some(&hash_of(b"one")), false).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        // Saving again from the first version is refused: someone (Claude) changed it meanwhile.
        match save_file(&p, "three", Some(&hash_of(b"one")), false) {
            Err(SaveErr::Changed { text, hash }) => { assert_eq!(text, "two"); assert_eq!(hash, h) }
            other => panic!("expected Changed, got {other:?}"),
        }
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        assert!(leftovers(&d).is_empty());
    }

    #[test]
    fn save_refuses_to_bring_back_a_deleted_file() {
        let d = tmpdir("deleted");
        let p = d.join("note.md");
        std::fs::write(&p, "one").unwrap();
        std::fs::remove_file(&p).unwrap();
        assert_eq!(save_file(&p, "mine", Some(&hash_of(b"one")), false), Err(SaveErr::Deleted));
        assert!(!p.exists());
        // "Save anyway" (force) does recreate it.
        save_file(&p, "mine", Some(&hash_of(b"one")), true).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "mine");
    }

    #[test]
    fn new_file_never_overwrites() {
        let d = tmpdir("new");
        let p = d.join("sub").join("new.md");
        save_file(&p, "a", None, false).unwrap();
        assert_eq!(save_file(&p, "b", None, false), Err(SaveErr::Exists));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "a");
    }

    #[cfg(unix)]
    #[test]
    fn permissions_kept_and_new_files_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmpdir("perm");
        let p = d.join("loot.txt");
        std::fs::write(&p, "x").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o640)).unwrap();
        save_file(&p, "y", Some(&hash_of(b"x")), false).unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o640);
        let n = d.join("fresh.txt");
        save_file(&n, "z", None, false).unwrap();
        assert_eq!(std::fs::metadata(&n).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn parallel_saves_from_the_same_version_only_one_wins() {
        let d = tmpdir("race");
        let p = d.join("note.md");
        std::fs::write(&p, "base").unwrap();
        let h = hash_of(b"base");
        let wins: Vec<bool> = (0..8)
            .map(|i| { let (p, h) = (p.clone(), h.clone()); std::thread::spawn(move || save_file(&p, &format!("w{i}"), Some(&h), false).is_ok()) })
            .collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).collect();
        assert_eq!(wins.iter().filter(|w| **w).count(), 1);
        assert!(leftovers(&d).is_empty());
    }

    #[test]
    fn event_log_numbers_and_bounds() {
        let mut log = EventLog::default();
        assert_eq!(log.push(r#"{"kind":"begin"}"#).unwrap(), (1, r#"{"seq":1,"kind":"begin"}"#.to_string()));
        assert_eq!(log.push("{}").unwrap().1, r#"{"seq":2}"#);
        assert!(log.push("not json").is_none());
        assert_eq!(log.after(1).len(), 1);
        let big = format!(r#"{{"text":"{}"}}"#, "x".repeat(1024 * 1024));
        for _ in 0..40 {
            log.push(&big);
        }
        assert!(log.bytes <= EVENT_HISTORY_BYTES);
        assert_eq!(log.next, 42); // numbers keep counting after old lines are dropped
        assert_eq!(log.lines.back().unwrap().0, 42);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_engagements_are_not_tabs() {
        let d = tmpdir("links");
        std::fs::create_dir_all(d.join("engagements").join("real")).unwrap();
        std::fs::create_dir_all(d.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(d.join("elsewhere"), d.join("engagements").join("linked")).unwrap();
        assert_eq!(engagements(&d), vec!["real".to_string()]);
        assert!(eng_dir(&d, "linked").is_none());
    }

    #[test]
    fn body_limit_fits_the_editor_limit() {
        // A file the editor opens (up to MAX_EDIT) must also fit in a save request, even fully escaped.
        assert!(SAVE_BODY_MAX as u64 >= MAX_EDIT * 6);
    }
}
