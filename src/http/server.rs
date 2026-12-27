//! The server side: one thread per connection, strict parsing, and a
//! deadline for each request.

use super::{Conn, Head, read_head};
use std::{
    fmt::Write as _,
    io::{self, BufReader, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

const MAX_HEAD: u64 = 16 * 1024;
const MAX_BODY: usize = 1024 * 1024;
const MAX_CONNECTIONS: usize = 64;
/// Time a client gets to send each request, so slow senders cannot hold a slot.
const REQUEST_TIME: Duration = Duration::from_secs(30);

pub struct Request<'a> {
    pub method: &'a str,
    /// Path and query, as sent.
    pub target: &'a str,
    head: &'a Head,
    pub body: Vec<u8>,
}

impl Request<'_> {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.header(name)
    }
}

pub struct Response {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub fn json(status: u16, body: String) -> Self {
        Self {
            status,
            headers: vec![("content-type", "application/json".into())],
            body: body.into(),
        }
    }

    pub fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

type Handler<'a> = dyn Fn(&Request) -> Response + Sync + 'a;

/// Accepts connections until the listener fails, one thread per connection.
pub fn serve(listener: TcpListener, handler: &Handler<'_>) -> io::Result<()> {
    let open = AtomicUsize::new(0);
    thread::scope(|scope| {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                // Usually a client that hung up early. Pause in case it is
                // a lasting condition, such as running out of file handles.
                thread::sleep(Duration::from_millis(50));
                continue;
            };
            if open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                open.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let open = &open;
            if thread::Builder::new()
                .spawn_scoped(scope, move || {
                    // A failed connection only affects its own client.
                    let _ = connection(stream, handler);
                    open.fetch_sub(1, Ordering::SeqCst);
                })
                .is_err()
            {
                open.fetch_sub(1, Ordering::SeqCst);
            }
        }
        Ok(())
    })
}

fn connection(tcp: TcpStream, handler: &Handler<'_>) -> io::Result<()> {
    // Send small response bodies without waiting for the header write to be acknowledged.
    tcp.set_nodelay(true)?;
    let mut reader = BufReader::new(Conn {
        tcp,
        tls: None,
        until: Instant::now(),
    });
    loop {
        reader.get_mut().until = Instant::now() + REQUEST_TIME;
        let Some((response, keep_alive)) = respond(&mut reader, handler)? else {
            return Ok(());
        };
        // The handler may have taken a while; give the reply its own time.
        reader.get_mut().until = Instant::now() + REQUEST_TIME;
        write_response(reader.get_mut(), &response, keep_alive)?;
        if !keep_alive {
            // Closing with unread input makes the OS reset the connection,
            // which can discard the reply. Let the client finish sending first.
            reader.get_ref().tcp.shutdown(Shutdown::Write)?;
            reader.get_mut().until = Instant::now() + Duration::from_secs(1);
            let _ = io::copy(&mut reader, &mut io::sink());
            return Ok(());
        }
    }
}

fn respond(
    reader: &mut BufReader<Conn>,
    handler: &Handler<'_>,
) -> io::Result<Option<(Response, bool)>> {
    let reject = |status| Ok(Some((Response::empty(status), false)));
    let on_error = |error: io::Error, too_large| match error.kind() {
        io::ErrorKind::InvalidData => reject(400),
        io::ErrorKind::FileTooLarge => reject(too_large),
        _ => Err(error),
    };
    let head = match read_head(reader, MAX_HEAD) {
        Ok(Some(head)) => head,
        Ok(None) => return Ok(None),
        Err(error) => return on_error(error, 431),
    };
    for name in [
        "host",
        "authorization",
        "origin",
        "content-type",
        "mcp-protocol-version",
    ] {
        if head.values(name).count() > 1 {
            return reject(400);
        }
    }
    let mut start = head.start.split(' ');
    let (Some(method), Some(target), Some("HTTP/1.1"), None) =
        (start.next(), start.next(), start.next(), start.next())
    else {
        return reject(400);
    };
    let body = match request_body(reader, &head) {
        Ok(body) => body,
        Err(error) => return on_error(error, 413),
    };
    let request = Request {
        method,
        target,
        head: &head,
        body,
    };
    Ok(Some((
        handler(&request),
        !head.has_token("connection", "close"),
    )))
}

fn request_body(reader: &mut impl io::BufRead, head: &Head) -> io::Result<Vec<u8>> {
    Ok(head.read_framed(reader, MAX_BODY)?.unwrap_or_default())
}

fn write_response(stream: &mut Conn, response: &Response, keep_alive: bool) -> io::Result<()> {
    // The reason phrase may be empty; clients go by the code.
    let mut head = format!(
        "HTTP/1.1 {} \r\ncache-control: no-store\r\ncontent-length: {}\r\n",
        response.status,
        response.body.len()
    );
    for (name, value) in &response.headers {
        let _ = write!(head, "{name}: {value}\r\n");
    }
    if !keep_alive {
        head.push_str("connection: close\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)
}

#[cfg(test)]
#[path = "../../tests/unit/http.rs"]
mod tests;
