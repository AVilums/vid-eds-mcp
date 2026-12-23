//! The client side: HTTPS requests to VID over kept-alive connections.

use super::{Conn, read_head};
use rustls::{ClientConfig, ClientConnection, RootCertStore, pki_types::ServerName};

use std::{
    fmt::Write as _,
    io::{self, BufReader, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

const MAX_HEAD: u64 = 64 * 1024;

const MAX_IDLE: usize = 4;
/// Idle connections older than this are closed rather than reused: a
/// network path may have dropped them without telling either end.
const MAX_IDLE_AGE: Duration = Duration::from_secs(60);
/// Time for each address but the last, so one unreachable address family
/// (often IPv6) does not use up the whole request.
const CONNECT_ATTEMPT: Duration = Duration::from_secs(5);

/// A finished HTTP exchange.
pub struct Reply {
    pub status: u16,
    pub retry_after_secs: Option<u64>,
    pub body: Vec<u8>,
}

/// HTTPS for a single fixed origin. No redirects, cookies or proxy credentials.
pub struct Client {
    host: &'static str,
    tls: Arc<ClientConfig>,
    idle: Mutex<Vec<(Instant, BufReader<Conn>)>>,
}

pub enum Method<'a> {
    Get,
    Delete,
    Post(&'a str),
}
impl Client {
    pub fn new(host: &'static str) -> Self {
        let roots = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        // Reuse ring for TLS and document hashing. This provider lacks post-quantum key exchange.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let config = ClientConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()
            .expect("ring supports the default TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
        Self {
            host,
            tls: Arc::new(config),
            idle: Mutex::default(),
        }
    }

    fn request(&self, path: &str, bearer: Option<&str>, method: Method<'_>) -> io::Result<String> {
        if !path.starts_with('/') || !path.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let (verb, body_len) = match method {
            Method::Get => ("GET", 0),
            Method::Delete => ("DELETE", 0),
            Method::Post(body) => ("POST", body.len()),
        };
        // Reserve space for the fixed headers and the full JSON payload.
        let mut request = String::with_capacity(
            256 + self.host.len() + path.len() + bearer.map_or(0, str::len) + body_len,
        );
        write!(request,
            "{verb} {path} HTTP/1.1\r\nhost: {}\r\nuser-agent: {}/{}\r\naccept: application/json\r\n",
            self.host,
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION")
        ).unwrap();
        if let Some(key) = bearer {
            if !key.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            write!(request, "authorization: Bearer {key}\r\n").unwrap();
        }
        if let Method::Post(body) = method {
            write!(
                request,
                "content-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        } else {
            request.push_str("\r\n");
        }

        Ok(request)
    }

    pub fn send(
        &self,
        path: &str,
        bearer: Option<&str>,
        method: Method<'_>,
        limit: usize,
    ) -> io::Result<Reply> {
        let request = self.request(path, bearer, method)?;
        let until = Instant::now() + Duration::from_secs(20);
        let mut conn = match self.take_idle() {
            Some(conn) => conn,
            None => self.connect(until)?,
        };
        // VID uses GET for some actions. Never replay a request implicitly.
        let (reply, reusable) = exchange(&mut conn, until, &request, limit)?;
        // Bytes past the reply would be misread as the next one.
        if reusable && conn.buffer().is_empty() {
            let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
            if idle.len() < MAX_IDLE {
                idle.push((Instant::now(), conn));
            }
        }
        Ok(reply)
    }

    /// An idle connection that is recent and that the server has not closed.
    /// A closed one has something to read: its end, or a TLS alert.
    fn take_idle(&self) -> Option<BufReader<Conn>> {
        let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        while let Some((since, conn)) = idle.pop() {
            if since.elapsed() >= MAX_IDLE_AGE {
                continue;
            }
            let tcp = &conn.get_ref().tcp;
            let quiet = tcp.set_nonblocking(true).is_ok()
                && tcp
                    .peek(&mut [0])
                    .is_err_and(|e| e.kind() == io::ErrorKind::WouldBlock)
                && tcp.set_nonblocking(false).is_ok();
            if quiet {
                return Some(conn);
            }
        }
        None
    }

    fn connect(&self, until: Instant) -> io::Result<BufReader<Conn>> {
        let addresses: Vec<_> = (self.host, 443).to_socket_addrs()?.collect();
        let mut failure = io::Error::from(io::ErrorKind::NotFound);
        for (i, address) in addresses.iter().enumerate() {
            let mut left = until.saturating_duration_since(Instant::now());
            if i + 1 < addresses.len() {
                left = left.min(CONNECT_ATTEMPT);
            }
            match TcpStream::connect_timeout(address, left.max(Duration::from_millis(1))) {
                Ok(tcp) => {
                    tcp.set_nodelay(true)?;
                    let name = ServerName::try_from(self.host).map_err(io::Error::other)?;
                    let tls = Some(
                        ClientConnection::new(self.tls.clone(), name).map_err(io::Error::other)?,
                    );
                    return Ok(BufReader::new(Conn { tcp, tls, until }));
                }
                Err(error) => failure = error,
            }
        }
        Err(failure)
    }
}

/// Sends a request and reads its reply. Returns whether the connection can
/// carry another request.
fn exchange(
    conn: &mut BufReader<Conn>,
    until: Instant,
    request: &str,
    limit: usize,
) -> io::Result<(Reply, bool)> {
    conn.get_mut().until = until;
    conn.get_mut().write_all(request.as_bytes())?;
    conn.get_mut().flush()?;
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let (status, head) = loop {
        let head = read_head(conn, MAX_HEAD)?.ok_or_else(bad)?;
        let mut parts = head.start.split(' ');
        if !matches!(parts.next(), Some("HTTP/1.1" | "HTTP/1.0")) {
            return Err(bad());
        }
        let status: u16 = parts
            .next()
            .filter(|s| s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse().ok())
            .ok_or_else(bad)?;
        if status == 101 {
            return Err(bad());
        }
        // Skip interim replies such as 100 Continue.
        if !(100..200).contains(&status) {
            break (status, head);
        }
    };
    let (body, framed) = if matches!(status, 204 | 304) {
        (Vec::new(), true)
    } else if let Some(body) = head.read_framed(conn, limit)? {
        (body, true)
    } else {
        let mut body = Vec::new();
        conn.take(limit as u64 + 1).read_to_end(&mut body)?;
        if body.len() > limit {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        (body, false)
    };
    let mut delays = head.values("retry-after");
    let retry_after_secs = match (status, delays.next(), delays.next()) {
        (429, Some(value), None) => retry_after(value, std::time::SystemTime::now()),
        _ => None,
    };
    let reply = Reply {
        status,
        body,
        retry_after_secs,
    };
    Ok((
        reply,
        framed && head.start.starts_with("HTTP/1.1 ") && !head.has_token("connection", "close"),
    ))
}

fn retry_after(value: &str, now: std::time::SystemTime) -> Option<u64> {
    if value.bytes().all(|b| b.is_ascii_digit()) {
        return value.parse().ok();
    }
    let date = chrono::NaiveDateTime::parse_from_str(value, "%a, %d %b %Y %H:%M:%S GMT").ok()?;
    let now = now.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let deadline = u64::try_from(date.and_utc().timestamp()).ok()?;
    deadline.checked_sub(now)
}

#[cfg(test)]
#[path = "../../tests/unit/https.rs"]
mod tests;
