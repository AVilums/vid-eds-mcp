//! Read bounded HTTP/1.1 requests with a deadline for the entire message.
use std::{
    io::{self, BufRead, Read, Write},
    net::TcpStream,
    time::Instant,
};

const MAX_HEAD: u64 = 16 * 1024;
const MAX_BODY: usize = 1024 * 1024;

pub(super) struct Conn {
    pub(super) tcp: TcpStream,
    pub(super) until: Instant,
}

fn remaining(until: Instant) -> io::Result<std::time::Duration> {
    until
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or(io::ErrorKind::TimedOut.into())
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.tcp.set_read_timeout(Some(remaining(self.until)?))?;
        self.tcp.read(buf)
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.tcp.set_write_timeout(Some(remaining(self.until)?))?;
        self.tcp.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

pub struct Request<'a> {
    pub method: &'a str,
    pub target: &'a str,
    pub(super) headers: Vec<(&'a str, &'a str)>,
    pub body: Vec<u8>,
}

impl Request<'_> {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.values(name).next()
    }

    pub(super) fn values(&self, name: &str) -> impl Iterator<Item = &str> {
        self.headers
            .iter()
            .filter(move |(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| *value)
    }

    pub(super) fn should_close(&self) -> bool {
        self.values("connection")
            .flat_map(|value| value.split(','))
            .any(|item| item.trim().eq_ignore_ascii_case("close"))
    }

    /// Requests without framing have no body.
    pub(super) fn read_body(&self, reader: &mut impl BufRead) -> io::Result<Vec<u8>> {
        // Reject duplicate or conflicting framing so proxies cannot split messages differently.
        let mut lengths = self.values("content-length");
        let mut encodings = self.values("transfer-encoding");
        match (lengths.next(), encodings.next()) {
            (None, None) => Ok(Vec::new()),
            (None, Some(value))
                if encodings.next().is_none() && value.eq_ignore_ascii_case("chunked") =>
            {
                read_chunked(reader)
            }
            (Some(value), None)
                if lengths.next().is_none()
                    && !value.is_empty()
                    && value.bytes().all(|b| b.is_ascii_digit()) =>
            {
                let length = value.parse().map_err(|_| io::ErrorKind::FileTooLarge)?;
                let mut body = Vec::new();
                append(reader, &mut body, length)?;
                Ok(body)
            }
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

/// Reads a message head of up to `MAX_HEAD` bytes. Returns None if the peer
/// closed the connection before sending anything. Lines must end in CRLF, as
/// a bare LF could split headers differently here than in a proxy.
pub(super) fn read_head<'a>(
    reader: &mut impl BufRead,
    raw: &'a mut Vec<u8>,
) -> io::Result<Option<Request<'a>>> {
    raw.clear();
    while !raw.ends_with(b"\r\n\r\n") {
        let room = MAX_HEAD.saturating_sub(raw.len() as u64);
        if room == 0 {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        if reader.by_ref().take(room).read_until(b'\n', raw)? == 0 {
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
    let invalid = io::ErrorKind::InvalidData;
    let mut slots = [httparse::EMPTY_HEADER; 128];
    let mut parsed = httparse::Request::new(&mut slots);
    if parsed.parse(raw) != Ok(httparse::Status::Complete(raw.len())) || parsed.version != Some(1) {
        return Err(invalid.into());
    }
    let mut headers = Vec::with_capacity(parsed.headers.len());
    for field in parsed.headers {
        let value = std::str::from_utf8(field.value).map_err(|_| invalid)?;
        headers.push((field.name, value));
    }
    Ok(Some(Request {
        method: parsed.method.ok_or(invalid)?,
        target: parsed.path.ok_or(invalid)?,
        headers,
        body: Vec::new(),
    }))
}

/// Appends `size` body bytes, keeping the whole body within `MAX_BODY`.
fn append(reader: &mut impl Read, body: &mut Vec<u8>, size: usize) -> io::Result<()> {
    if body.len().saturating_add(size) > MAX_BODY {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let start = body.len();
    body.resize(start + size, 0);
    reader.read_exact(&mut body[start..])
}

/// Limit framing overhead independently of the decoded body.
fn read_chunked(reader: &mut impl BufRead) -> io::Result<Vec<u8>> {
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
        append(reader, &mut body, size)?;
        if read_line(reader, &mut line)? != 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
}
