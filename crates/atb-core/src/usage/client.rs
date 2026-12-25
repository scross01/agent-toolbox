//! client: a part of the usage read.

use super::*;
use std::time::Instant;

/// A failed request, with the io kind kept: a daemon that accepted the socket
/// and then went quiet is a different cause on screen from one that is not
/// running at all.
#[derive(Debug)]
pub(super) struct HttpErr {
    kind: io::ErrorKind,
    detail: String,
}

pub(super) fn http_get(
    addr: &str,
    path: &str,
    token: Option<&str>,
) -> Result<(u16, Value), HttpErr> {
    if token.is_some_and(|value| !crate::secrets::header_value_ok(value)) {
        return Err(HttpErr::other("the token contains a line break"));
    }
    let mut stream = connect(addr)?;
    let mut request = format!(
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAccept: application/json\r\nAccept-Encoding: identity\r\n"
    );
    if let Some(token) = token {
        request.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    request.push_str("\r\n");

    stream.write_all(request.as_bytes())?;
    // One deadline for the whole response, not one per read: a daemon that
    // answers a byte at a time would otherwise extend the window forever.
    // The connect handshake keeps its own TIMEOUT, so one request is bounded
    // by at most two of them.
    let deadline = Instant::now() + TIMEOUT;
    // A daemon that streams without end must not grow this process: one byte
    // over the cap is enough to know the response is not ours to parse.
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(HttpErr::from(io::Error::new(
                io::ErrorKind::TimedOut,
                "the daemon did not finish its response in time",
            )));
        }
        stream.set_read_timeout(Some(remaining))?;
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > MAX_RESPONSE {
                    return Err(HttpErr::other("the response is too large"));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            // On Unix a socket read timeout reports `WouldBlock`, not
            // `TimedOut`. The loop top turns an expired deadline into the one
            // `TimedOut` error, so a per-read timeout only goes around again.
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(error) => return Err(error.into()),
        }
    }

    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_ref(), ""));
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    // De-chunk if the server ignored Accept-Encoding and used chunked framing.
    let body = if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        dechunk(body.as_bytes())
    } else {
        body.as_bytes().to_vec()
    };

    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    Ok((status, value))
}

fn connect(addr: &str) -> Result<TcpStream, HttpErr> {
    // Resolve every address, then connect only to a socket that is loopback.
    // Sending the bearer token after checking a hostname prefix would let a name
    // that resolves off-machine receive it. `localhost` can resolve to `::1`
    // first while the daemon listens on `127.0.0.1`, so try each candidate.
    let mut last_error = None;
    for candidate in loopback_only(addr.to_socket_addrs()?) {
        match TcpStream::connect_timeout(&candidate, TIMEOUT) {
            Ok(stream) => {
                // The connect timeout covers only the handshake. A listener that
                // accepts and then says nothing would otherwise wedge the
                // caller forever.
                stream.set_read_timeout(Some(TIMEOUT))?;
                stream.set_write_timeout(Some(TIMEOUT))?;
                return Ok(stream);
            }
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.map(HttpErr::from).unwrap_or_else(|| {
        HttpErr::other("the endpoint does not resolve to a loopback address; no token was sent")
    }))
}

/// The addresses a token may be sent to: loopback only. Pulled out of
/// `connect` so the filter is tested on literals, with no DNS or socket.
fn loopback_only<I: Iterator<Item = std::net::SocketAddr>>(addrs: I) -> Vec<std::net::SocketAddr> {
    addrs
        .filter(|candidate| candidate.ip().is_loopback())
        .collect()
}

/// The declared body size of the response, in bytes. Agents View answers in
/// small JSON documents; anything this large is not a summary this build reads.
const MAX_RESPONSE: usize = 8 << 20;

/// De-chunk over bytes, not `str`: the server's chunk size counts bytes, so a
/// boundary can fall inside a multi-byte character, and slicing a string there
/// would panic.
fn dechunk(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(split) = rest.windows(2).position(|window| window == b"\r\n") {
        let size_line = &rest[..split];
        let tail = &rest[split + 2..];
        // A size line may carry extensions (`a;ext=1`); only the size counts.
        let size_text = size_line.split(|byte| *byte == b';').next().unwrap_or(b"");
        let Ok(size_text) = std::str::from_utf8(size_text) else {
            break;
        };
        let Ok(size) = usize::from_str_radix(size_text.trim(), 16) else {
            // A line this build cannot read: keep what was read and stop rather
            // than inventing a boundary for the rest.
            break;
        };
        if size == 0 {
            // Trailers follow the last chunk; the body ends before them.
            break;
        }
        let take = tail.len().min(size);
        out.extend_from_slice(&tail[..take]);
        rest = &tail[take..];
        while rest.starts_with(b"\r\n") {
            rest = &rest[2..];
        }
    }
    out
}

impl HttpErr {
    pub(super) fn other(detail: impl Into<String>) -> Self {
        Self {
            kind: io::ErrorKind::Other,
            detail: detail.into(),
        }
    }

    /// The socket timed out: the daemon may be there but is not answering.
    pub(super) fn is_timeout(&self) -> bool {
        matches!(
            self.kind,
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
        )
    }
}

impl std::fmt::Display for HttpErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail)
    }
}

impl From<io::Error> for HttpErr {
    fn from(error: io::Error) -> Self {
        Self {
            kind: error.kind(),
            detail: error.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    #[test]
    fn only_loopback_addresses_can_receive_the_token() {
        let addrs = ["127.0.0.1:1", "192.0.2.1:1", "[::1]:1"]
            .map(|addr| addr.parse::<SocketAddr>().expect("a socket address"));
        assert_eq!(
            loopback_only(addrs.into_iter()),
            vec![
                "127.0.0.1:1".parse::<SocketAddr>().unwrap(),
                "[::1]:1".parse::<SocketAddr>().unwrap(),
            ],
            "the order is kept and only the off-machine address is dropped"
        );
    }

    /// One request against a fake daemon: the answer is parsed, and the bytes
    /// the daemon received carry the path and the bearer token.
    #[test]
    fn a_request_carries_the_path_and_the_bearer_token() {
        use std::net::TcpListener;
        use std::sync::mpsc;

        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback listener");
        let addr = listener.local_addr().expect("its address");
        let (sent, captured) = mpsc::channel();
        let daemon = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("one connection");
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                match stream.read(&mut byte) {
                    Ok(1) => request.push(byte[0]),
                    _ => break,
                }
            }
            sent.send(String::from_utf8_lossy(&request).into_owned())
                .ok();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                .expect("the answer");
        });

        let (status, body) =
            http_get(&addr.to_string(), "/api/ping", Some("tok")).expect("an answer");
        // No sleep: the daemon sends the request before it answers.
        let request = captured
            .recv_timeout(Duration::from_secs(5))
            .expect("the captured request");
        daemon.join().expect("the daemon thread");

        assert_eq!(status, 200);
        assert_eq!(body, serde_json::json!({}));
        assert!(request.contains("GET /api/ping HTTP/1.1"), "{request}");
        assert!(request.contains("Authorization: Bearer tok"), "{request}");
    }

    /// A daemon that accepts and then drips one byte at a time: every read
    /// succeeds inside its own timeout, so only the request-wide deadline can
    /// stop it. Loopback only, and the thread is joined.
    #[test]
    fn a_dripping_daemon_hits_the_request_deadline() {
        use std::net::TcpListener;

        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a loopback listener");
        let addr = listener.local_addr().expect("its address");
        let daemon = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("one connection");
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                match stream.read(&mut byte) {
                    Ok(1) => request.push(byte[0]),
                    _ => return,
                }
            }
            // Keep the socket busy, one byte every 100 ms, until the client
            // gives up (the write fails) or a hard cap keeps the join short.
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(3) && stream.write_all(b"x").is_ok() {
                std::thread::sleep(Duration::from_millis(100));
            }
        });

        let started = Instant::now();
        let error = http_get(&addr.to_string(), "/api/ping", None).expect_err("a deadline");
        assert_eq!(error.kind, io::ErrorKind::TimedOut, "{error}");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the deadline bounds the request: {:?}",
            started.elapsed()
        );
        daemon.join().expect("the daemon thread");
    }

    /// TEST-NET-1 is a parsed literal, so the filter refuses it without DNS or
    /// a listener: the failure is the filter's, not the network's.
    #[test]
    fn a_non_loopback_endpoint_is_refused_before_a_request() {
        let error = connect("192.0.2.1:1").expect_err("no loopback address");
        assert!(error.to_string().contains("no token was sent"), "{error}");
    }

    #[test]
    fn a_chunk_extension_and_a_trailer_do_not_lose_the_body() {
        assert_eq!(dechunk(b"5;foo=bar\r\nhello\r\n0\r\n"), b"hello");
        assert_eq!(
            dechunk(b"5\r\nhello\r\n0\r\nX-Trailer: v\r\n"),
            b"hello",
            "the body ends at the last chunk, not after the trailers"
        );
    }

    #[test]
    fn a_size_line_this_build_cannot_read_keeps_what_was_read() {
        assert_eq!(dechunk(b"2\r\nok\r\nzz\r\nrest"), b"ok");
    }

    /// A chunk boundary inside a multi-byte character is a byte split, not a
    /// character split: the bytes are reassembled before any decoding.
    #[test]
    fn a_chunk_boundary_inside_a_character_keeps_its_bytes() {
        let text = "héllo";
        let bytes = text.as_bytes();
        // `h` then the two bytes of `é`, with the size counting bytes.
        let body = [
            b"1\r\n",
            &bytes[..1],
            b"\r\n2\r\n",
            &bytes[1..3],
            b"\r\n3\r\n",
            &bytes[3..],
            b"\r\n0\r\n",
        ]
        .concat();
        let decoded = String::from_utf8(dechunk(&body)).expect("the bytes are valid UTF-8");
        assert_eq!(decoded, text);
    }
}
