use super::*;
use std::io::{Read, Write};

fn exchange(raw: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (peer, _) = listener.accept().unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let worker = thread::spawn(move || {
        connection(peer, &|request| {
            Response::json(200, format!("{{\"echo\":{}}}", request.body.len()))
        })
        .unwrap();
    });
    stream.write_all(raw.as_bytes()).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    worker.join().unwrap();
    reply
}

#[test]
fn keeps_connections_open_and_limits_requests() {
    let two = "\r\nPOST /a HTTP/1.1\r\nContent-Length: 2\r\n\r\nhiGET /b HTTP/1.1\r\nConnection: close\r\n\r\n";
    let reply = exchange(two);
    assert_eq!(reply.matches("HTTP/1.1 200 ").count(), 2, "{reply}");
    assert!(reply.contains("{\"echo\":2}") && reply.ends_with("{\"echo\":0}"));

    let chunked = "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n2\r\nhi\r\n0\r\n\r\n";
    assert!(exchange(chunked).ends_with(r#"{"echo":2}"#));
    let large = "POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n";
    assert!(exchange(large).starts_with("HTTP/1.1 413"));
    assert!(exchange("nonsense\r\n\r\n").starts_with("HTTP/1.1 400"));
    for line in [
        "GET / HTTP/1.0",
        "GET / HTTP/1.1 extra",
        "G@T / HTTP/1.1",
        "GET /invalid path HTTP/1.1",
    ] {
        assert!(
            exchange(&format!("{line}\r\n\r\n")).starts_with("HTTP/1.1 400"),
            "{line}"
        );
    }
    // Ambiguous lengths could let a proxy and this server split requests differently.
    for head in [
        "Content-Length: 1\r\nContent-Length: 2",
        "Content-Length : 1",
        "Content-Length: +1",
        "Content-Length:",
        "Content-Length: 1\r\nContent-Length: 1",
        "Transfer-Encoding: chunked\r\nTransfer-Encoding: chunked",
        "X: a\nContent-Length: 1",
        "Host: x\r\n\nContent-Length: 1",
    ] {
        let raw = format!("POST / HTTP/1.1\r\n{head}\r\n\r\nxx");
        assert!(exchange(&raw).starts_with("HTTP/1.1 400"), "{head}");
    }
    let huge = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(20_000));
    assert!(exchange(&huge).starts_with("HTTP/1.1 431"));
}

#[test]
fn decodes_chunks_without_consuming_the_next_request() {
    let mut head = Request {
        method: "POST",
        target: "/",
        body: Vec::new(),
        headers: vec![("Transfer-Encoding", "Chunked")],
    };
    let mut input = &b"2;ext=x\r\nhi\r\n1\r\n!\r\n0\r\nX-End: yes\r\n\r\nGET"[..];
    assert_eq!(head.read_body(&mut input).unwrap(), b"hi!");
    assert_eq!(input, b"GET");
    for bad in [
        "+2\r\nhi\r\n0\r\n\r\n",
        "1\r\naX\r\n0\r\n\r\n",
        "0\n\n",
        "1\r\n",
    ] {
        assert!(head.read_body(&mut bad.as_bytes()).is_err());
    }
    assert_eq!(
        head.read_body(&mut &b"100001\r\n"[..]).unwrap_err().kind(),
        io::ErrorKind::FileTooLarge
    );
    for extra in ["Content-Length", "Transfer-Encoding"] {
        head.headers.push((extra, "0"));
        assert!(head.read_body(&mut &b"0\r\n\r\n"[..]).is_err());
        head.headers.pop();
    }
}
