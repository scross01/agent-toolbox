//! A loopback-only server for the browser build of the panel.
//!
//! The desktop app talks to the same core through Tauri commands; this exists so
//! the UI can be driven and reviewed without bundling. What is reachable: the
//! snapshot, a plan, the apply of a plan this process itself produced, and the
//! one setting in the user's own config file. Plans are held in memory and never
//! travel as file contents.

use atb_core::edit::{PendingPlans, ShellError};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How many handlers may run at once. Loopback review does not need more, and
/// the cap keeps a runaway client from spawning threads without bound.
const MAX_CONNECTIONS: usize = 64;
/// A request line or one header line over this length is refused before parse.
const MAX_LINE: u64 = 8 * 1024;

/// The policy the Tauri window runs under, served to the browser build so the
/// two surfaces cannot drift apart.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost; frame-ancestors 'none'";

/// The whole request must arrive within this window; each read gets what is
/// left of it, so a slow client cannot hold a handler forever.
const REQUEST_BUDGET: Duration = Duration::from_secs(15);
/// A request with more header lines than this is not a browser request.
const MAX_HEADERS: usize = 100;
/// A body over this size is refused rather than truncated.
const MAX_BODY: usize = 1 << 20;

struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
    host: Option<String>,
    origin: Option<String>,
    content_type: Option<String>,
    authorization: Option<String>,
}

/// The port the listener actually bound. `--port 0` asks the OS for a free
/// port, so the requested number is not the one to print or to gate `Host` on.
fn bound_port(listener: &TcpListener, requested: u16) -> u16 {
    listener
        .local_addr()
        .map(|addr| addr.port())
        .unwrap_or(requested)
}

pub fn run(port: u16, dir: PathBuf) -> i32 {
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("atb: cannot bind 127.0.0.1:{port}: {error}");
            return 3;
        }
    };
    // Every later consumer (the printed URL, the Host gate, the origin
    // allowlist) must use the bound port; only the bind error above may name
    // what was requested.
    let port = bound_port(&listener, port);
    let token = new_token();
    println!(
        "atb: serving http://127.0.0.1:{port} (UI from {})",
        dir.display()
    );
    println!("atb: open http://127.0.0.1:{port}/#token={token}");
    println!("atb: the API needs this run's token; it is not stored anywhere");

    let pending: Arc<PendingPlans> = Arc::new(PendingPlans::new());
    let cache: Arc<atb_core::cache::SnapshotCache> = Arc::new(Default::default());
    let active = Arc::new(AtomicUsize::new(0));

    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            // A client that does not read its refusal must not park the accept
            // loop; this is the only write made outside a handler thread.
            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
            let _ = respond(
                &mut stream,
                503,
                &Response::error("too many connections; retry shortly"),
            );
            continue;
        }
        let dir = dir.clone();
        let pending = Arc::clone(&pending);
        let cache = Arc::clone(&cache);
        let active = Arc::clone(&active);
        let token = token.clone();
        std::thread::spawn(move || {
            // The guard releases the slot even if a handler panics, so one bad
            // request cannot shrink the cap for the life of the process.
            let _slot = Slot(active);
            let _ = handle(stream, &dir, &pending, &cache, port, &token);
        });
    }
    0
}

/// One occupied connection slot, returned on drop.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// 128 bits from two OS-seeded `RandomState`s: unpredictable to a local process
/// without adding an RNG dependency.
fn new_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut first = RandomState::new().build_hasher();
    first.write_u64(RandomState::new().hash_one(0u64));
    format!(
        "{:016x}{:016x}",
        first.finish(),
        RandomState::new().hash_one(1u64)
    )
}

/// What is left of the request's budget, never zero, so a read fails promptly
/// instead of blocking forever once the deadline has passed.
fn left(deadline: Instant) -> Duration {
    deadline
        .saturating_duration_since(Instant::now())
        .max(Duration::from_millis(200))
}

fn handle(
    mut stream: TcpStream,
    dir: &Path,
    pending: &Arc<PendingPlans>,
    cache: &Arc<atb_core::cache::SnapshotCache>,
    port: u16,
    token: &str,
) -> std::io::Result<()> {
    // A client that connects and says nothing must not park this thread for the
    // life of the process.
    let deadline = Instant::now() + REQUEST_BUDGET;
    stream.set_read_timeout(Some(left(deadline)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let reader_stream = stream.try_clone()?;
    let mut reader = BufReader::new(reader_stream);

    let mut request_line = String::new();
    let read = reader
        .by_ref()
        .take(MAX_LINE)
        .read_line(&mut request_line)?;
    if read == 0 {
        return Ok(());
    }
    // `take` stopped before a newline: the line is longer than this server reads.
    if !request_line.ends_with('\n') {
        respond(
            &mut stream,
            400,
            &Response::error("request line is too long"),
        )?;
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let mut host: Option<String> = None;
    let mut origin: Option<String> = None;
    let mut content_type: Option<String> = None;
    let mut authorization: Option<String> = None;
    let mut content_length = 0usize;
    let mut length_error = false;
    let mut header_lines = 0usize;
    loop {
        header_lines += 1;
        if header_lines > MAX_HEADERS {
            respond(&mut stream, 400, &Response::error("too many header lines"))?;
            return Ok(());
        }
        stream.set_read_timeout(Some(left(deadline)))?;
        let mut header = String::new();
        let read = reader.by_ref().take(MAX_LINE).read_line(&mut header)?;
        if read == 0 {
            break;
        }
        if !header.ends_with('\n') {
            respond(
                &mut stream,
                400,
                &Response::error("header line is too long"),
            )?;
            return Ok(());
        }
        let trimmed = header.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim().to_string();
            match key.as_str() {
                "host" => host = Some(value),
                "origin" => origin = Some(value),
                "content-type" => content_type = Some(value),
                "authorization" => authorization = Some(value),
                "content-length" => match value.parse::<usize>() {
                    Ok(length) => content_length = length,
                    Err(_) => length_error = true,
                },
                _ => {}
            }
        }
    }

    if length_error {
        respond(
            &mut stream,
            400,
            &Response::error("content-length is not a number"),
        )?;
        return Ok(());
    }
    if content_length > MAX_BODY {
        respond(
            &mut stream,
            413,
            &Response::error("body is larger than 1 MiB"),
        )?;
        return Ok(());
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let request = Request {
        method,
        path,
        body,
        host,
        origin,
        content_type,
        authorization,
    };
    let (status, payload) = route(&request, dir, pending, cache, port, token);
    respond(&mut stream, status, &payload)
}

fn route(
    request: &Request,
    dir: &Path,
    pending: &Arc<PendingPlans>,
    cache: &Arc<atb_core::cache::SnapshotCache>,
    port: u16,
    token: &str,
) -> (u16, Response) {
    // A request is addressed to this listener by name. Without this check a page
    // on a foreign hostname that resolves to 127.0.0.1 (DNS rebinding) can read
    // the snapshot and config before any origin check runs.
    if !host_allowed(request.host.as_deref(), port) {
        return (403, Response::error("unexpected Host header"));
    }
    let method = request.method.as_str();
    let path = match request.path.split_once('?') {
        Some((path, _query)) => path,
        None => request.path.as_str(),
    };
    // One spelling for the gate, the route match and the static server: a
    // browser may send `//snapshot.json` or `/./snapshot.json` for the same file.
    let path = normalise_path(path);
    let path = path.as_str();
    // The token is the process boundary: a local process that did not read the
    // startup line is not this user in this session. Every API route and the
    // snapshot the static build reads sit behind it.
    let protected = path.starts_with("/api/")
        || path
            .rsplit('/')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case("snapshot.json"));
    if protected && !authorised(request.authorization.as_deref(), token) {
        return (
            401,
            Response::error("this run's token is required; open the URL atb serve printed"),
        );
    }
    let body = request.body.as_slice();
    let origin = request.origin.as_ref();
    let content_type = request.content_type.as_deref();

    if method == "GET" {
        return match path {
            "/api/snapshot" | "/snapshot.json" => {
                // The explicit Rescan asks for fresh; everything else reads the
                // cache the app's own writes invalidate.
                let snapshot = if request
                    .path
                    .split_once('?')
                    .is_some_and(|(_, query)| query.split('&').any(|pair| pair == "fresh=1"))
                {
                    cache.fresh()
                } else {
                    cache.get()
                };
                json_checked(&*snapshot)
            }
            // The snapshot already carries usage. This route stays for a client
            // that wants only that resource, without a scan.
            "/api/usage" => {
                // This server outlives an edit to registry.toml.
                atb_core::registry::reload();
                json_checked(&atb_core::usage::fetch())
            }
            "/api/health" => json_checked(&serde_json::json!({ "ok": true })),
            // The setting the Usage panel edits, so a browser build can change
            // it without a terminal. Only this key, never the file wholesale.
            "/api/config" => json_checked(&atb_core::config::view()),
            // An unknown API path is not a page: the browser gets a JSON 404,
            // not the app's index.html with a 200.
            _ if path.starts_with("/api/") => (404, Response::error("not found")),
            _ => serve_static(path, dir),
        };
    }

    if method != "POST" {
        return (405, Response::error("method not allowed"));
    }

    // Same-origin only. A cross-site form cannot set a JSON content type, and a
    // cross-origin fetch is refused here before anything is built.
    if let Some(origin) = origin {
        let allowed = [
            format!("http://127.0.0.1:{port}"),
            format!("http://localhost:{port}"),
        ];
        if !allowed.iter().any(|candidate| candidate == origin) {
            return (403, Response::error("cross-origin request refused"));
        }
    }
    // Exactly JSON, or JSON with parameters: `application/jsonp` cannot ride in
    // on a prefix match.
    if !content_type
        .is_some_and(|value| value == "application/json" || value.starts_with("application/json;"))
    {
        return (415, Response::error("expected application/json"));
    }

    match path {
        // A deliberate start, never part of a scan. The core runs the same
        // command the CLI does, so the two shells cannot diverge.
        "/api/usage/start" => match atb_core::usage::start_daemon() {
            Ok(()) => {
                // The snapshot carries usage: a started daemon changes it.
                cache.invalidate();
                json_checked(&serde_json::json!({ "started": true }))
            }
            Err(error) => (
                500,
                Response::error(&atb_core::secrets::redact_text(&error)),
            ),
        },
        "/api/config" => {
            let Ok(request) = decode::<atb_core::config::SaveConfigRequest>(body) else {
                return (400, Response::error("body is not a config request"));
            };
            match atb_core::config::save(&request) {
                Ok(()) => {
                    cache.invalidate();
                    json_checked(&atb_core::config::view())
                }
                Err(error) => (core_status(&error), Response::error(&error.to_string())),
            }
        }
        // The persisted ignore toggle: the same store the CLI edits, so the
        // window, the browser build and `atb doctor` cannot disagree.
        "/api/findings/ignore" => {
            let Ok(request) = decode::<atb_core::ignore::IgnoreRequest>(body) else {
                return (400, Response::error("body is not an ignore request"));
            };
            match atb_core::ignore::set(&request) {
                Ok(entries) => {
                    cache.invalidate();
                    json_checked(&entries)
                }
                Err(error) => (core_status(&error), Response::error(&error.to_string())),
            }
        }
        "/api/mcp/plan" => {
            let Ok(request) = decode::<atb_core::edit::ToggleMcpRequest>(body) else {
                return (400, Response::error("body is not a toggle request"));
            };
            match pending.plan(
                &request.agent,
                &request.name,
                request.file.as_deref(),
                request.enabled,
            ) {
                Ok(view) => json_checked(&view),
                Err(error) => (409, Response::shell_error(&error)),
            }
        }
        // The removal of one agent's entry for a server, previewed the same
        // way as a toggle.
        "/api/mcp/delete" => {
            let Ok(request) = decode::<atb_core::edit::DeleteMcpRequest>(body) else {
                return (400, Response::error("body is not a delete request"));
            };
            match pending.plan_delete(&request.agent, &request.name, request.file.as_deref()) {
                Ok(view) => json_checked(&view),
                Err(error) => (409, Response::shell_error(&error)),
            }
        }
        // A skill file with every link that points at it.
        "/api/skills/delete" => {
            let Ok(request) = decode::<atb_core::edit::SkillPathRequest>(body) else {
                return (400, Response::error("body is not a skill request"));
            };
            match pending.plan_skill_delete(&request.path) {
                Ok(view) => json_checked(&view),
                Err(error) => (409, Response::shell_error(&error)),
            }
        }
        // One skill's SKILL.md, rendered by the panel's viewer.
        "/api/skills/manifest" => {
            let Ok(request) = decode::<atb_core::edit::SkillPathRequest>(body) else {
                return (400, Response::error("body is not a skill request"));
            };
            match atb_core::skills::read_manifest(&request.path) {
                Ok(manifest) => json_checked(&manifest),
                Err(error) => (core_status(&error), Response::error(&error.to_string())),
            }
        }
        // One skill against the upstream tree its install record names. The
        // only route that uses the network, and it writes nothing: the browser
        // asks for it with a click, never on load.
        "/api/skills/verify" => {
            let Ok(request) = decode::<atb_core::edit::SkillPathRequest>(body) else {
                return (400, Response::error("body is not a skill request"));
            };
            match atb_core::skills::verify(&request.path) {
                Ok(check) => json_checked(&check),
                Err(error) => (core_status(&error), Response::error(&error.to_string())),
            }
        }
        // One symlink to a skill; the file it points at stays.
        "/api/skills/unlink" => {
            let Ok(request) = decode::<atb_core::edit::SkillPathRequest>(body) else {
                return (400, Response::error("body is not a skill request"));
            };
            match pending.plan_skill_unlink(&request.path) {
                Ok(view) => json_checked(&view),
                Err(error) => (409, Response::shell_error(&error)),
            }
        }
        "/api/mcp/apply" => {
            let Ok(request) = decode::<atb_core::edit::ApplyRequest>(body) else {
                return (400, Response::error("body is not an apply request"));
            };
            match atb_core::edit::apply_and_invalidate(pending, cache, &request.id) {
                Ok(applied) => json_checked(&atb_core::write::AppliedView {
                    applied: true,
                    write: applied,
                }),
                // A spent id is the client's mistake; a write that failed is ours.
                Err(error @ ShellError::Message { .. }) => (404, Response::shell_error(&error)),
                Err(error @ ShellError::Io { .. }) => (500, Response::shell_error(&error)),
            }
        }
        // The journal and the undo the CLI already exposes: read-only until a
        // plan was applied, and undo consumes the entry.
        "/api/journal" => journal_response(&atb_core::write::data_dir()),
        "/api/undo" => {
            let answer = undo_response(body, &atb_core::write::data_dir());
            if answer.0 == 200 {
                cache.invalidate();
            }
            answer
        }
        _ => (404, Response::error("not found")),
    }
}

/// The journal and undo routes over a given data directory: the listener
/// passes the real one, and a test passes a scratch directory so it never
/// touches the developer's journal.
fn journal_response(data_dir: &Path) -> (u16, Response) {
    match atb_core::write::journal_in_checked(data_dir) {
        Ok(entries) => json_checked(&entries),
        // The history is unknown, not empty: say so instead of serving a
        // shorter list that hides entries undo can still see.
        Err(error) => (
            500,
            Response::error(&format!("cannot read the journal: {error}")),
        ),
    }
}

fn undo_response(body: &[u8], data_dir: &Path) -> (u16, Response) {
    let Ok(request) = decode::<atb_core::edit::UndoRequest>(body) else {
        return (400, Response::error("body is not an undo request"));
    };
    match atb_core::write::undo_in(request.id.as_deref(), data_dir) {
        Ok(undone) => json_checked(&undone),
        Err(error) => (500, Response::error(&error.to_string())),
    }
}

/// Decode one request from the core's own struct. A malformed body and a missing
/// field are both the client's mistake; the caller names the shape it expected.
fn decode<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, ()> {
    serde_json::from_slice(body).map_err(|_| ())
}

/// A response that could not be serialised is a server failure, never an
/// empty 200.
fn json_checked<T: serde::Serialize>(value: &T) -> (u16, Response) {
    match serde_json::to_vec(value) {
        Ok(body) => (200, Response::bytes("application/json", body)),
        Err(error) => (
            500,
            Response::error(&format!("cannot serialise the answer: {error}")),
        ),
    }
}

/// The status a core refusal or io failure gets on every route but apply.
fn core_status(error: &atb_core::error::CoreError) -> u16 {
    match error {
        atb_core::error::CoreError::Refused(_) => 409,
        atb_core::error::CoreError::Io(_) => 500,
    }
}

fn host_allowed(host: Option<&str>, port: u16) -> bool {
    let Some(host) = host else {
        return false;
    };
    let host = host.trim().to_ascii_lowercase();
    // The listener is IPv4-only, so `[::1]` names an authority it never has.
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

/// This run's token, from the bearer header the page sends. Pure, so the rule
/// is tested without a socket.
fn authorised(authorization: Option<&str>, token: &str) -> bool {
    let Some(value) = authorization else {
        return false;
    };
    let expected = format!("Bearer {token}");
    if value.len() != expected.len() {
        return false;
    }
    // Fold every byte so the time does not depend on the matching prefix.
    value
        .bytes()
        .zip(expected.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

/// The request path the gate and the static server both use: empty and `.`
/// segments are dropped (a browser or curl may send `//` or `/.`), `..` is
/// kept so the static server can refuse it, and a trailing slash survives.
fn normalise_path(path: &str) -> String {
    let trailing = path.len() > 1 && path.ends_with('/');
    let mut out = String::from("/");
    let mut first = true;
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if !first {
            out.push('/');
        }
        out.push_str(segment);
        first = false;
    }
    if trailing && out != "/" {
        out.push('/');
    }
    out
}

fn serve_static(path: &str, dir: &Path) -> (u16, Response) {
    let rel = if path == "/" {
        "index.html".to_string()
    } else {
        path.trim_start_matches('/').to_string()
    };
    if rel.contains("..") {
        return (400, Response::error("bad path"));
    }
    // Resolve both sides and compare: a link inside the UI folder that points
    // outside it must not read the file it names.
    let Ok(root) = std::fs::canonicalize(dir) else {
        return (404, Response::error("the UI folder is not there"));
    };
    if let Some(file) = canonical_file(&root, &rel) {
        if let Ok(bytes) = std::fs::read(&file) {
            return (200, Response::bytes(mime_for(&rel), bytes));
        }
    }
    // Single-page fallback, also confined to the served folder.
    match canonical_file(&root, "index.html") {
        Some(file) => match std::fs::read(file) {
            Ok(bytes) => (200, Response::bytes("text/html; charset=utf-8", bytes)),
            Err(_) => (404, Response::error("not found")),
        },
        None => (
            404,
            Response::bytes(
                "text/plain",
                b"not found: build the UI with `npm run build` in ui/".to_vec(),
            ),
        ),
    }
}

/// A file under `root` after resolving links. `None` means the path leaves the
/// folder, or does not exist.
fn canonical_file(root: &Path, rel: &str) -> Option<PathBuf> {
    let real = std::fs::canonicalize(root.join(rel)).ok()?;
    real.starts_with(root).then_some(real)
}

fn mime_for(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

pub struct Response {
    content_type: &'static str,
    body: Vec<u8>,
}

impl Response {
    fn bytes(content_type: &'static str, body: Vec<u8>) -> Self {
        Self { content_type, body }
    }

    fn json<T: serde::Serialize>(value: &T) -> Self {
        Self {
            content_type: "application/json",
            body: serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec()),
        }
    }

    fn error(message: &str) -> Self {
        Self::json(&serde_json::json!({ "error": message }))
    }

    /// One error shape for both shells: a refusal is `{"error": …}`, and an
    /// unexpected io failure adds `"kind": "io"` so a client can tell them apart.
    fn shell_error(error: &ShellError) -> Self {
        match error {
            ShellError::Message { message } => Self::error(message),
            ShellError::Io { detail } => {
                Self::json(&serde_json::json!({ "error": detail, "kind": "io" }))
            }
        }
    }
}

fn respond(stream: &mut TcpStream, status: u16, response: &Response) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nContent-Security-Policy: {CSP}\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n",
        response.content_type,
        response.body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::{
        authorised, bound_port, decode, host_allowed, journal_response, new_token, normalise_path,
        serve_static, undo_response,
    };

    /// One capability and the name it has on each shell. Both shells call the
    /// same core function, so a capability that exists on one side only is a
    /// gap a user will meet. A new capability must be written down here on both
    /// sides, or this test fails. A read-only resource may be route-only; a
    /// command with no route is not allowed, except the Tauri-only ones below.
    struct Capability {
        name: &'static str,
        commands: &'static [&'static str],
        routes: &'static [&'static str],
    }

    const CAPABILITIES: &[Capability] = &[
        Capability {
            name: "snapshot",
            commands: &["snapshot"],
            routes: &["/api/snapshot"],
        },
        // /api/usage is a read-only resource route for clients outside the
        // window; the window reads usage from the snapshot, so there is no Tauri
        // command to pair with it.
        Capability {
            name: "usage resource",
            commands: &[],
            routes: &["/api/usage"],
        },
        Capability {
            name: "config",
            commands: &["config", "save_config"],
            routes: &["/api/config"],
        },
        Capability {
            name: "finding ignore",
            commands: &["ignore_finding"],
            routes: &["/api/findings/ignore"],
        },
        Capability {
            name: "mcp plan",
            commands: &["mcp_plan"],
            routes: &["/api/mcp/plan"],
        },
        Capability {
            name: "mcp delete",
            commands: &["mcp_delete_plan"],
            routes: &["/api/mcp/delete"],
        },
        Capability {
            name: "mcp apply",
            commands: &["mcp_apply"],
            routes: &["/api/mcp/apply"],
        },
        Capability {
            name: "journal",
            commands: &["journal"],
            routes: &["/api/journal"],
        },
        Capability {
            name: "undo",
            commands: &["undo_write"],
            routes: &["/api/undo"],
        },
        Capability {
            name: "skill delete",
            commands: &["skill_delete_plan"],
            routes: &["/api/skills/delete"],
        },
        Capability {
            name: "skill unlink",
            commands: &["skill_unlink_plan"],
            routes: &["/api/skills/unlink"],
        },
        Capability {
            name: "skill manifest",
            commands: &["skill_manifest"],
            routes: &["/api/skills/manifest"],
        },
        Capability {
            name: "skill verify",
            commands: &["skill_verify"],
            routes: &["/api/skills/verify"],
        },
        Capability {
            name: "usage start",
            commands: &["start_agents_view"],
            routes: &["/api/usage/start"],
        },
    ];

    /// Tauri commands with no HTTP route: they open a path in the file manager
    /// or its default app, which a page served to a browser cannot do.
    const TAURI_ONLY: &[&str] = &["reveal", "edit"];

    /// A route with no capability behind it: liveness, and the saved-snapshot
    /// alias the static build reads.
    const SERVE_ONLY: &[&str] = &["/api/health", "/snapshot.json"];

    fn read(path: &str) -> String {
        std::fs::read_to_string(format!("{}/{path}", env!("CARGO_MANIFEST_DIR")))
            .unwrap_or_else(|error| panic!("read {path}: {error}"))
    }

    /// The names inside `generate_handler![…]`, in source order.
    fn commands(source: &str) -> Vec<String> {
        let head = "generate_handler![";
        let start = source.find(head).expect("generate_handler list") + head.len();
        let body = &source[start..];
        let end = body.find("])").expect("generate_handler end");
        body[..end]
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// Every `"/api/…"` and `"/snapshot.json"` literal before the test module.
    /// The cut keeps this test's own table out of the parse.
    fn routes(source: &str) -> Vec<String> {
        let body = source.split("#[cfg(test)]").next().unwrap_or(source);
        let mut found = Vec::new();
        for prefix in ["/api/", "/snapshot.json"] {
            let needle = format!("\"{prefix}");
            for (index, _) in body.match_indices(&needle) {
                let rest = &body[index + 1..];
                if let Some(end) = rest.find('"') {
                    let route = &rest[..end];
                    // A bare prefix (`"/api/"`) is a guard, not a route; only a
                    // path after it names one.
                    if route != "/api/" {
                        found.push(route.to_string());
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    /// The literals `ui/src/api.ts` sends: shell command names and HTTP routes.
    fn ui_calls(src: &str) -> (Vec<String>, Vec<String>) {
        let mut commands = Vec::new();
        let mut routes = Vec::new();
        for line in src.lines() {
            let target = if line.contains("invokeShell") {
                Some(&mut commands)
            } else if line.contains("postJson") {
                Some(&mut routes)
            } else {
                None
            };
            if let Some(list) = target {
                if let Some(literal) = first_quoted(line) {
                    list.push(literal);
                }
            }
        }
        (commands, routes)
    }

    fn first_quoted(line: &str) -> Option<String> {
        let start = line.find('"')? + 1;
        let end = line[start..].find('"')? + start;
        Some(line[start..end].to_string())
    }

    #[test]
    fn only_the_listener_authority_is_accepted() {
        assert!(host_allowed(Some("127.0.0.1:7901"), 7901));
        assert!(host_allowed(Some("localhost:7901"), 7901));
        // The listener never binds IPv6, so this authority is refused too.
        assert!(!host_allowed(Some("[::1]:7901"), 7901));
        assert!(!host_allowed(Some("evil.example:7901"), 7901));
        assert!(!host_allowed(Some("127.0.0.1:1"), 7901));
        assert!(!host_allowed(None, 7901));
    }

    /// `--port 0` must be usable: the OS picks the port, and every later
    /// consumer (URL, Host gate) uses that one, not the requested zero.
    #[test]
    fn a_port_zero_listener_reports_its_bound_port() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let bound = bound_port(&listener, 0);
        assert_ne!(bound, 0);
        assert!(host_allowed(Some(&format!("127.0.0.1:{bound}")), bound));
        assert!(!host_allowed(Some("127.0.0.1:0"), bound));
    }

    #[test]
    fn a_request_needs_this_run_token() {
        assert!(!authorised(None, "t"));
        assert!(authorised(Some("Bearer t"), "t"));
        // Another run's token, a prefix of this one, or a longer value is not it.
        assert!(!authorised(Some("Bearer u"), "t"));
        assert!(!authorised(Some("Bearer tt"), "t"));
        assert!(!authorised(Some("t"), "t"));
        // The right prefix with a wrong last byte is refused: the compare reads
        // every byte, it does not stop at the first difference.
        assert!(!authorised(Some("Bearer u"), "v"));
        assert!(!authorised(Some("Bearer tok"), "toj"));
    }

    /// The routes take their data directory so this runs on a scratch journal,
    /// never the developer's: an unknown id restores nothing and is not an
    /// error, and a body that is not an undo request is the client's mistake.
    #[test]
    fn the_journal_and_undo_routes_work_on_a_scratch_journal() {
        let dir = std::env::temp_dir().join(format!("atb-serve-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        std::fs::write(
            dir.join("journal.jsonl"),
            "{\"id\":\"p1\",\"at\":\"1\",\"target\":\"/tmp/x\",\"backup\":\"/tmp/b\",\"op\":\"mcp.toggle\",\"kind\":\"text\"}\n",
        )
        .expect("a journal line");

        let (status, response) = journal_response(&dir);
        assert_eq!(status, 200);
        let body = String::from_utf8(response.body).expect("json is utf-8");
        assert!(body.contains("\"p1\""), "{body}");

        let (status, response) = undo_response(br#"{"id":"no-such-plan"}"#, &dir);
        assert_eq!(status, 200);
        assert_eq!(response.body, b"0");

        let (status, _) = undo_response(b"not json", &dir);
        assert_eq!(status, 400);

        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(dir.join("journal.jsonl"))
            .expect("the journal")
            .write_all(b"not json\n")
            .expect("a corrupt line");
        let (status, response) = journal_response(&dir);
        assert_eq!(status, 500, "a corrupt journal is not an empty history");
        let body = String::from_utf8(response.body).expect("json is utf-8");
        assert!(body.contains("cannot read the journal"), "{body}");
        assert!(body.contains("journal line 2"), "{body}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_adapter_http_decode_preserves_wire_contract() {
        use atb_core::config::{SaveConfigRequest, SettingPatch};
        let patch = |body: &str| {
            decode::<SaveConfigRequest>(body.as_bytes())
                .expect("a config request decodes")
                .patch()
        };

        let omitted = patch("{}");
        assert_eq!(
            omitted.agentsview_url,
            SettingPatch::Clear,
            "a missing URL clears the override"
        );
        assert_eq!(
            omitted.agentsview_token,
            SettingPatch::Keep,
            "an omitted token leaves the stored token intact"
        );

        let nulls = patch(r#"{"agentsview_url":null,"agentsview_token":null}"#);
        assert_eq!(nulls.agentsview_url, SettingPatch::Clear);
        assert_eq!(nulls.agentsview_token, SettingPatch::Keep);

        let blank = patch(r#"{"agentsview_url":"  ","agentsview_token":""}"#);
        assert_eq!(blank.agentsview_url, SettingPatch::Clear);
        assert_eq!(blank.agentsview_token, SettingPatch::Clear);

        let set = patch(r#"{"agentsview_url":"http://127.0.0.1:9000","agentsview_token":"tok"}"#);
        assert_eq!(
            set.agentsview_url,
            SettingPatch::Set("http://127.0.0.1:9000".into())
        );
        assert_eq!(set.agentsview_token, SettingPatch::Set("tok".into()));

        assert!(decode::<SaveConfigRequest>(br#"{"agentsview_url":42}"#).is_err());
    }

    #[test]
    fn a_run_token_is_128_bits_and_differs_per_run() {
        let first = new_token();
        let second = new_token();
        assert_eq!(first.len(), 32);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(first, second);
    }

    fn scratch_ui(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("atb-serve-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<html>app</html>").unwrap();
        dir
    }

    fn request(method: &str, path: &str, body: &[u8]) -> super::Request {
        super::Request {
            method: method.into(),
            path: path.into(),
            body: body.to_vec(),
            host: Some("127.0.0.1:7901".into()),
            origin: None,
            content_type: None,
            authorization: Some("Bearer tok".into()),
        }
    }

    /// The route gate's refusals, pinned: auth, Host, origin, content type,
    /// method, unknown paths and the body cap. Only refusal branches run here:
    /// a request that reached a handler could write the developer's `$HOME`.
    #[test]
    fn the_route_gate_refuses_before_it_serves() {
        let dir = scratch_ui("route");
        let pending = std::sync::Arc::new(atb_core::edit::PendingPlans::new());
        let cache = std::sync::Arc::new(atb_core::cache::SnapshotCache::default());
        let status =
            |request: &super::Request| super::route(request, &dir, &pending, &cache, 7901, "tok").0;

        let mut unauth = request("GET", "/api/snapshot", b"");
        unauth.authorization = None;
        assert_eq!(status(&unauth), 401, "the API needs the token");
        let mut unauth = request("GET", "/snapshot.json", b"");
        unauth.authorization = None;
        assert_eq!(status(&unauth), 401, "the snapshot needs the token");
        // A snapshot file exists, so a 200 here would be a real read, not a fallback.
        std::fs::write(dir.join("snapshot.json"), "{}").unwrap();
        for alias in ["//snapshot.json", "/./snapshot.json", "/Snapshot.json"] {
            let mut aliased = request("GET", alias, b"");
            aliased.authorization = None;
            assert_eq!(status(&aliased), 401, "{alias} reaches the same file");
        }
        let mut authorised = request("GET", "//snapshot.json", b"");
        authorised.authorization = Some("Bearer tok".into());
        assert_eq!(status(&authorised), 200, "the token still opens it");
        assert_eq!(status(&request("GET", "/api/health", b"")), 200);

        let mut evil_host = request("GET", "/", b"");
        evil_host.host = Some("evil.example:7901".into());
        assert_eq!(status(&evil_host), 403, "Host is checked before auth");

        let mut cross = request("POST", "/api/config", b"{}");
        cross.origin = Some("http://evil.example".into());
        assert_eq!(status(&cross), 403);
        assert_eq!(status(&request("POST", "/api/config", b"{}")), 415);
        let mut text = request("POST", "/api/config", b"{}");
        text.content_type = Some("text/plain".into());
        assert_eq!(status(&text), 415);
        let mut typed = request("POST", "/api/config", br#"{"agentsview_url": 42}"#);
        typed.content_type = Some("application/json".into());
        assert_eq!(status(&typed), 400, "a body that cannot deserialize");
        let mut broken = request("POST", "/api/config", b"not json");
        broken.content_type = Some("application/json".into());
        assert_eq!(status(&broken), 400);
        assert_eq!(status(&request("DELETE", "/api/config", b"")), 405);
        let mut unknown = request("POST", "/api/unknown", b"{}");
        unknown.content_type = Some("application/json".into());
        assert_eq!(status(&unknown), 404);
        assert_eq!(
            status(&request("GET", "/nope.js", b"")),
            200,
            "the single-page fallback serves index.html"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The parser's own bounds, over a real socket pair: an oversized body is
    /// refused before it is read, and an over-long header line before it is parsed.
    #[test]
    fn the_request_parser_enforces_its_bounds() {
        use std::io::{Read, Write};
        let dir = scratch_ui("bounds");
        let pending = std::sync::Arc::new(atb_core::edit::PendingPlans::new());
        let cache = std::sync::Arc::new(atb_core::cache::SnapshotCache::default());

        // The client writes exactly what the server will read (no unread bytes
        // at close), so the response is never discarded by a reset.
        let round_trip = |raw: String| {
            let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let raw = raw.replace("PORT", &port.to_string());
            let client = std::thread::spawn(move || {
                let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                    .unwrap();
                stream.write_all(raw.as_bytes()).unwrap();
                stream.shutdown(std::net::Shutdown::Write).unwrap();
                let mut response = String::new();
                stream.read_to_string(&mut response).unwrap();
                response
            });
            let (stream, _) = listener.accept().unwrap();
            super::handle(stream, &dir, &pending, &cache, port, "tok").unwrap();
            client.join().unwrap()
        };

        let big = round_trip(
            "GET / HTTP/1.1\r\nHost: 127.0.0.1:PORT\r\nContent-Length: 2000000\r\n\r\n".into(),
        );
        assert!(big.starts_with("HTTP/1.1 413"), "{big}");

        // Exactly MAX_LINE bytes without a newline: the server reads them all,
        // then refuses the over-long request line.
        let mut long = "GET / HTTP/1.1\r\nHost: 127.0.0.1:PORT\r\nX-Long: ".to_string();
        long.push_str(&"a".repeat(super::MAX_LINE as usize - long.len()));
        let long = round_trip(long);
        assert!(long.starts_with("HTTP/1.1 400"), "{long}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A core refusal and an io failure get one status each, on every route.
    #[test]
    fn a_core_error_maps_to_one_status() {
        use atb_core::error::CoreError;
        assert_eq!(super::core_status(&CoreError::Refused("x".into())), 409);
        assert_eq!(
            super::core_status(&CoreError::Io(std::io::Error::other("x"))),
            500
        );
    }

    /// A value that cannot be serialised is a 500, never an empty 200.
    #[test]
    fn a_failed_serialisation_is_a_500() {
        struct Broken;
        impl serde::Serialize for Broken {
            fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
                Err(serde::ser::Error::custom("broken"))
            }
        }
        let (status, response) = super::json_checked(&Broken);
        assert_eq!(status, 500);
        let body = String::from_utf8_lossy(&response.body);
        assert!(body.contains("broken"), "{body}");
    }

    /// The window and the server serve one policy: the constant below and the
    /// Tauri config are two copies, and this is what makes them fail loudly.
    #[test]
    fn the_window_and_the_server_serve_one_csp() {
        let config: serde_json::Value =
            serde_json::from_str(&read("../../src-tauri/tauri.conf.json"))
                .expect("the Tauri config parses");
        assert_eq!(config["app"]["security"]["csp"], super::CSP);
    }

    /// The gate and the static server see one canonical spelling.
    #[test]
    fn the_served_path_is_normalised_once() {
        for (raw, want) in [
            ("//snapshot.json", "/snapshot.json"),
            ("/./snapshot.json", "/snapshot.json"),
            ("/a//b/", "/a/b/"),
            ("/", "/"),
            ("/../x", "/../x"),
        ] {
            assert_eq!(normalise_path(raw), want, "{raw}");
        }
    }

    /// A link in the UI folder cannot read a file outside it.
    #[cfg(unix)]
    #[test]
    fn a_static_link_cannot_leave_the_ui_folder() {
        let dir = std::env::temp_dir().join(format!("atb-serve-static-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("ui");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.html"), "app").unwrap();
        std::fs::write(dir.join("secret.txt"), "SECRET").unwrap();
        std::os::unix::fs::symlink(dir.join("secret.txt"), root.join("leak.txt")).unwrap();

        let (status, response) = serve_static("/leak.txt", &root);
        assert_eq!(status, 200, "the single-page fallback answers");
        assert!(
            !response.body.windows(6).any(|w| w == b"SECRET"),
            "the link was refused"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn both_shells_expose_the_same_capabilities() {
        let tauri = commands(&read("../../src-tauri/src/lib.rs"));
        let http = routes(&read("src/serve.rs"));

        for capability in CAPABILITIES {
            for command in capability.commands {
                assert!(
                    tauri.iter().any(|name| name == command),
                    "the Tauri shell does not expose `{command}` ({}); serve does",
                    capability.name
                );
            }
            for route in capability.routes {
                assert!(
                    http.iter().any(|path| path == route),
                    "serve does not expose `{route}` ({}); the Tauri shell does",
                    capability.name
                );
            }
        }

        let known_commands: Vec<&str> = CAPABILITIES
            .iter()
            .flat_map(|capability| capability.commands.iter().copied())
            .chain(TAURI_ONLY.iter().copied())
            .collect();
        for command in &tauri {
            assert!(
                known_commands.contains(&command.as_str()),
                "Tauri command `{command}` has no row in the capability table"
            );
        }

        let known_routes: Vec<&str> = CAPABILITIES
            .iter()
            .flat_map(|capability| capability.routes.iter().copied())
            .chain(SERVE_ONLY.iter().copied())
            .collect();
        for route in &http {
            assert!(
                known_routes.contains(&route.as_str()),
                "serve route `{route}` has no row in the capability table"
            );
        }

        // The reverse direction is deliberately not asserted: the table also
        // carries CLI-only capabilities with no UI caller.
        let (ui_commands, ui_routes) = ui_calls(&read("../../ui/src/api.ts"));
        for command in ui_commands {
            assert!(
                tauri.iter().any(|name| name == &command),
                "api.ts sends `{command}`, which the Tauri shell does not expose"
            );
        }
        for route in ui_routes {
            assert!(
                http.iter().any(|path| path == &route),
                "api.ts sends `{route}`, which serve does not expose"
            );
        }
    }
}
