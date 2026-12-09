//! A loopback-only server for the browser build of the panel.
//!
//! The desktop app talks to the same core through Tauri commands; this exists so
//! the UI can be driven and reviewed without bundling. What is reachable: the
//! snapshot, a plan, the apply of a plan this process itself produced, and the
//! one setting in the user's own config file. Plans are held in memory and never
//! travel as file contents.

use atb_core::edit::{PendingPlans, ShellError};
use atb_core::scan;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// The policy the Tauri window runs under, served to the browser build so the
/// two surfaces cannot drift apart.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; font-src https://fonts.gstatic.com; img-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost";

struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
    origin: Option<String>,
    content_type: Option<String>,
}

pub fn run(port: u16, dir: PathBuf) -> i32 {
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("atb: cannot bind 127.0.0.1:{port}: {error}");
            return 3;
        }
    };
    println!(
        "atb: serving http://127.0.0.1:{port} (UI from {})",
        dir.display()
    );
    println!("atb: POST /api/* is open while this process runs");

    let pending: Arc<PendingPlans> = Arc::new(PendingPlans::new());

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let dir = dir.clone();
        let pending = Arc::clone(&pending);
        std::thread::spawn(move || {
            let _ = handle(stream, &dir, &pending, port);
        });
    }
    0
}

fn handle(
    mut stream: TcpStream,
    dir: &Path,
    pending: &Arc<PendingPlans>,
    port: u16,
) -> std::io::Result<()> {
    // A client that connects and says nothing must not park this thread for the
    // life of the process.
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let reader_stream = stream.try_clone()?;
    let mut reader = BufReader::new(reader_stream);

    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let mut origin: Option<String> = None;
    let mut content_type: Option<String> = None;
    let mut content_length = 0usize;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 {
            break;
        }
        let trimmed = header.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim().to_string();
            match key.as_str() {
                "origin" => origin = Some(value),
                "content-type" => content_type = Some(value),
                "content-length" => content_length = value.parse().unwrap_or(0),
                _ => {}
            }
        }
    }

    let mut body = vec![0u8; content_length.min(1 << 20)];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let request = Request {
        method,
        path,
        body,
        origin,
        content_type,
    };
    let (status, payload) = route(&request, dir, pending, port);
    respond(&mut stream, status, &payload)
}

fn route(request: &Request, dir: &Path, pending: &Arc<PendingPlans>, port: u16) -> (u16, Response) {
    let method = request.method.as_str();
    let path = request.path.split('?').next().unwrap_or("/");
    let body = request.body.as_slice();
    let origin = request.origin.as_ref();
    let content_type = request.content_type.as_deref();

    if method == "GET" {
        return match path {
            "/api/snapshot" | "/snapshot.json" => (200, Response::json(&scan::scan())),
            // Usage is its own resource: a scan stays a filesystem read, and the
            // Usage destination asks for this whenever it is opened or refreshed.
            "/api/usage" => (200, Response::json(&atb_core::usage::fetch())),
            "/api/health" => (200, Response::json(&serde_json::json!({ "ok": true }))),
            // The setting the Usage panel edits, so a browser build can change
            // it without a terminal. Only this key, never the file wholesale.
            "/api/config" => (200, Response::json(&atb_core::config::view())),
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
    if !content_type.is_some_and(|value| value.starts_with("application/json")) {
        return (415, Response::error("expected application/json"));
    }

    let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) else {
        return (400, Response::error("body is not JSON"));
    };

    match path {
        "/api/config" => {
            let url = json
                .get("agentsview_url")
                .and_then(|value| value.as_str())
                .map(str::to_string);
            match atb_core::config::save_agentsview_url(url.as_deref()) {
                Ok(()) => (200, Response::json(&atb_core::config::view())),
                Err(error) => (400, Response::error(&error)),
            }
        }
        "/api/mcp/plan" => {
            let agent = json
                .get("agent")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let name = json
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            // The file the row shows: a server declared twice needs it, or the
            // plan could edit a different file than the one pressed.
            let file = json.get("file").and_then(|v| v.as_str());
            let enabled = json
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match pending.plan(agent, name, file, enabled) {
                Ok(view) => (200, Response::json(&view)),
                Err(error) => (409, Response::shell_error(&error)),
            }
        }
        // The removal of one agent's entry for a server, previewed the same
        // way as a toggle.
        "/api/mcp/delete" => {
            let agent = json
                .get("agent")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let name = json
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let file = json.get("file").and_then(|v| v.as_str());
            match pending.plan_delete(agent, name, file) {
                Ok(view) => (200, Response::json(&view)),
                Err(error) => (409, Response::shell_error(&error)),
            }
        }
        // A skill file with every link that points at it.
        "/api/skills/delete" => {
            let path = json
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            match pending.plan_skill_delete(path) {
                Ok(view) => (200, Response::json(&view)),
                Err(error) => (409, Response::shell_error(&error)),
            }
        }
        // One skill's SKILL.md, rendered by the panel's viewer.
        "/api/skills/manifest" => {
            let path = json
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            match atb_core::skills::read_manifest(path) {
                Ok(manifest) => (200, Response::json(&manifest)),
                Err(error) => (409, Response::error(&error)),
            }
        }
        // One skill against the upstream tree its install record names. The
        // only route that uses the network, and it writes nothing: the browser
        // asks for it with a click, never on load.
        "/api/skills/verify" => {
            let path = json
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            match atb_core::skills::verify(path) {
                Ok(check) => (200, Response::json(&check)),
                Err(error) => (409, Response::error(&error)),
            }
        }
        // One symlink to a skill; the file it points at stays.
        "/api/skills/unlink" => {
            let path = json
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            match pending.plan_skill_unlink(path) {
                Ok(view) => (200, Response::json(&view)),
                Err(error) => (409, Response::shell_error(&error)),
            }
        }
        "/api/mcp/apply" => {
            let Some(id) = json.get("id").and_then(|v| v.as_str()) else {
                return (400, Response::error("missing plan id"));
            };
            match pending.apply(id) {
                Ok(applied) => (
                    200,
                    Response::json(&serde_json::json!({
                        "applied": true,
                        "id": applied.id,
                        "target": applied.target,
                        "backup": applied.backup,
                    })),
                ),
                // A spent id is the client's mistake; a write that failed is ours.
                Err(error @ ShellError::Message { .. }) => (404, Response::shell_error(&error)),
                Err(error @ ShellError::Io { .. }) => (500, Response::shell_error(&error)),
            }
        }
        _ => (404, Response::error("not found")),
    }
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
    let file = dir.join(&rel);
    if let Ok(bytes) = std::fs::read(&file) {
        return (200, Response::bytes(mime_for(&rel), bytes));
    }
    // Single-page fallback.
    match std::fs::read(dir.join("index.html")) {
        Ok(bytes) => (200, Response::bytes("text/html; charset=utf-8", bytes)),
        Err(_) => (
            404,
            Response::bytes(
                "text/plain",
                b"not found: build the UI with `npm run build` in ui/".to_vec(),
            ),
        ),
    }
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
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        415 => "Unsupported Media Type",
        _ => "Internal Server Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nContent-Security-Policy: {CSP}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        response.content_type,
        response.body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}
