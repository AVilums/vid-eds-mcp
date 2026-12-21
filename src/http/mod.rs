//! HTTP/1.1 as this program needs it: a client for VID and a server for
//! MCP clients, sharing one strict message reader.

mod client;
mod server;

pub use client::{Client, Method, Reply};
pub use server::{Request, Response, serve};

use rustls::ClientConnection;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Instant,
};

/// A TCP connection, TLS-encrypted for https, whose reads and writes fail
/// once `until` passes, however slowly data trickles in.
struct Conn {
    tcp: TcpStream,
    tls: Option<ClientConnection>,
    until: Instant,
}

enum Direction {
    Read,
    Write,
}

impl Conn {
    /// Bounds the next socket operation by the deadline. TLS bounds
    /// both directions, because a TLS write may read to finish the handshake.
    fn arm(&self, direction: Direction) -> io::Result<()> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if self.tls.is_some() || matches!(direction, Direction::Read) {
            self.tcp.set_read_timeout(Some(left))?;
        }
        if self.tls.is_some() || matches!(direction, Direction::Write) {
            self.tcp.set_write_timeout(Some(left))?;
        }
        Ok(())
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.arm(Direction::Read)?;
        match &mut self.tls {
            Some(tls) => rustls::Stream::new(tls, &mut self.tcp).read(buf),
            None => self.tcp.read(buf),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.arm(Direction::Write)?;
        match &mut self.tls {
            Some(tls) => rustls::Stream::new(tls, &mut self.tcp).write(buf),
            None => self.tcp.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.tls.is_some() {
            self.arm(Direction::Write)?;
        }
        match &mut self.tls {
            Some(tls) => rustls::Stream::new(tls, &mut self.tcp).flush(),
            None => Ok(()),
        }
    }
}

/// A message's start line and headers.
struct Head {
    start: String,
    headers: Vec<(String, String)>,
}

impl Head {
    fn header(&self, name: &str) -> Option<&str> {
        self.values(name).next()
    }

    fn values(&self, name: &str) -> impl Iterator<Item = &str> {
        self.headers
            .iter()
            .filter(move |(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Whether a comma-separated header such as Connection lists `token`.
    fn has_token(&self, name: &str, token: &str) -> bool {
        self.values(name)
            .flat_map(|value| value.split(','))
            .any(|item| item.trim().eq_ignore_ascii_case(token))
    }

    /// None means no framing. Requests then have no body, replies end at EOF.
    fn read_framed(&self, reader: &mut impl BufRead, limit: usize) -> io::Result<Option<Vec<u8>>> {
        let mut encodings = self.values("transfer-encoding");
        if let Some(encoding) = encodings.next() {
            if self.header("content-length").is_some()
                || encodings.next().is_some()
                || !encoding.eq_ignore_ascii_case("chunked")
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            return read_chunked(reader, limit).map(Some);
        }
        let Some(length) = self.content_length()? else {
            return Ok(None);
        };
        let mut body = Vec::new();
        read_body(reader, &mut body, length, limit)?;
        Ok(Some(body))
    }

    /// The Content-Length, if there is exactly one and it is all digits.
    /// Anything looser could let a proxy split messages differently.
    fn content_length(&self) -> io::Result<Option<usize>> {
        let mut values = self.values("content-length");
        match (values.next(), values.next()) {
            (None, _) => Ok(None),
            (Some(value), None)
                if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) =>
            {
                value
                    .parse()
                    .map(Some)
                    .map_err(|_| io::ErrorKind::FileTooLarge.into())
            }
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

/// Reads a message head of up to `limit` bytes. Returns None if the peer
/// closed the connection before sending anything. Lines must end in CRLF, as
/// a bare LF could split headers differently here than in a proxy.
fn read_head(reader: &mut BufReader<Conn>, limit: u64) -> io::Result<Option<Head>> {
    let mut raw = Vec::new();
    while !raw.ends_with(b"\r\n\r\n") {
        let room = limit.saturating_sub(raw.len() as u64);
        if room == 0 {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        if reader.by_ref().take(room).read_until(b'\n', &mut raw)? == 0 {
            if raw.is_empty() {
                return Ok(None);
            }
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if raw.ends_with(b"\n") && !raw.ends_with(b"\r\n") {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if raw == b"\r\n" {
            raw.clear(); // An empty line before a message is allowed.
        }
    }
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let end = raw.iter().position(|&b| b == b'\r').ok_or_else(invalid)?;
    let start = std::str::from_utf8(&raw[..end])
        .map_err(|_| invalid())?
        .to_owned();
    if !raw[end..].starts_with(b"\r\n") || start.chars().any(char::is_control) {
        return Err(invalid());
    }
    let raw = &raw[end + 2..];
    let mut slots = [httparse::EMPTY_HEADER; 128];
    let Ok(httparse::Status::Complete((used, parsed))) = httparse::parse_headers(raw, &mut slots)
    else {
        return Err(invalid());
    };
    if used != raw.len() {
        return Err(invalid());
    }
    let mut headers = Vec::with_capacity(parsed.len());
    for field in parsed {
        let value = std::str::from_utf8(field.value).map_err(|_| invalid())?;
        headers.push((field.name.to_owned(), value.to_owned()));
    }
    Ok(Some(Head { start, headers }))
}

/// Appends `size` body bytes, keeping the whole body within `limit`.
fn read_body(
    reader: &mut impl Read,
    body: &mut Vec<u8>,
    size: usize,
    limit: usize,
) -> io::Result<()> {
    if body.len().saturating_add(size) > limit {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let start = body.len();
    body.resize(start + size, 0);
    reader.read_exact(&mut body[start..])
}

/// Limit framing overhead independently of the decoded body.
fn read_chunked(reader: &mut impl BufRead, limit: usize) -> io::Result<Vec<u8>> {
    let mut budget = 64 * 1024u64;
    let mut line = Vec::new();
    let mut read_line = |reader: &mut dyn BufRead, line: &mut Vec<u8>| -> io::Result<usize> {
        line.clear();
        let n = reader.take(budget.min(1024)).read_until(b'\n', line)?;
        budget -= n as u64;
        line.strip_suffix(b"\r\n")
            .map(<[u8]>::len)
            .ok_or(io::ErrorKind::InvalidData.into())
    };
    let mut body = Vec::new();
    loop {
        let len = read_line(reader, &mut line)?;
        let digits = line[..len].split(|b| *b == b';').next().unwrap_or_default();
        if digits.is_empty() || !digits.iter().all(u8::is_ascii_hexdigit) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let size = usize::from_str_radix(std::str::from_utf8(digits).unwrap(), 16)
            .map_err(|_| io::ErrorKind::FileTooLarge)?;
        if size == 0 {
            while read_line(reader, &mut line)? != 0 {} // Discard trailers.
            return Ok(body);
        }
        read_body(reader, &mut body, size, limit)?;
        if read_line(reader, &mut line)? != 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
}
