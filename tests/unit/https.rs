use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener},
};

impl Client {
    pub(crate) fn loopback(addr: SocketAddr) -> Self {
        Self::at(format!("http://{addr}"))
    }
}

fn exchange(
    path: &str,
    key: Option<&str>,
    method: Method<'_>,
    wire: &str,
) -> (Result<Reply, ErrorKind>, String, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = Client::loopback(listener.local_addr().unwrap());
    std::thread::scope(|scope| {
        let request = scope.spawn(|| client.send(path, key, method, 3));
        let (peer, _) = listener.accept().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut reader = BufReader::new(peer);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
        }
        let headers = headers.to_ascii_lowercase();
        let len = headers
            .lines()
            .find_map(|s| s.strip_prefix("content-length: "))
            .map(|n| n.parse().unwrap())
            .unwrap_or(0);
        let mut body = vec![0; len];
        reader.read_exact(&mut body).unwrap();
        write!(reader.get_mut(), "HTTP/1.1 {wire}").unwrap();
        reader
            .get_mut()
            .shutdown(std::net::Shutdown::Write)
            .unwrap();
        (
            request.join().unwrap(),
            headers,
            String::from_utf8(body).unwrap(),
        )
    })
}

#[test]
fn separates_public_and_authenticated_requests() {
    let (reply, headers, _) = exchange(
        "/api/help/docs/default",
        None,
        Method::Get,
        "200 OK\r\nContent-Length: 0\r\n\r\n",
    );
    reply.unwrap();
    assert!(headers.starts_with("get /api/help/docs/default http/1.1\r\n"));
    assert!(!headers.contains("authorization:"));
    let client = Client::new();
    assert_eq!(client.origin, "https://eds.vid.gov.lv");
    assert!(
        client
            .send("/api/doc", Some("invalid\nkey"), Method::Get, 3)
            .is_err()
    );
    assert!(client.send("/api/doc\r\n", None, Method::Get, 3).is_err());
}

#[test]
fn post_frames_json_by_byte_length() {
    let body = r#"{"name":"Ā"}"#;
    let (reply, headers, payload) = exchange(
        "/api/doc/mnv6",
        Some("dummy"),
        Method::Post(body),
        "201 Created\r\nContent-Length: 1\r\n\r\n1",
    );
    assert_eq!(reply.unwrap().status, 201);
    assert!(headers.starts_with("post /api/doc/mnv6 http/1.1\r\n"));
    assert!(headers.contains("authorization: bearer dummy\r\n"));
    assert!(headers.contains("content-type: application/json\r\n"));
    assert_eq!(payload, body);
}

#[test]
fn does_not_follow_redirects_for_actions() {
    for method in [Method::Get, Method::Post("{}"), Method::Delete] {
        let (reply, _, _) = exchange(
            "/api/doc/1/validate",
            Some("dummy"),
            method,
            "307 Temporary Redirect\r\nLocation: /other\r\nContent-Length: 0\r\n\r\n",
        );
        assert_eq!(reply.unwrap().status, 307);
    }
}

#[test]
fn bounded_responses_with_different_framing() {
    let response = |wire: &str| exchange("/api/doc", None, Method::Get, wire).0;
    for (wire, expected) in [
        ("200 OK\r\n\r\nabc", "abc"),
        ("200 OK\r\nContent-Length: 0\r\n\r\n", ""),
        ("204 No Content\r\n\r\n", ""),
        ("304 Not Modified\r\nContent-Length: 30\r\n\r\n", ""),
        (
            "200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n",
            "abc",
        ),
    ] {
        let reply = response(wire).unwrap();
        assert_eq!(reply.body, expected.as_bytes());
    }
    for wire in [
        "200 OK\r\nContent-Length: 3\r\n\r\nab",
        "200 OK\r\n\r\nabcd",
        "200 OK\r\nContent-Length: 4\r\n\r\nabcd",
        "200 OK\r\nContent-Length: 0\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
    ] {
        assert!(response(wire).is_err());
    }
}

#[test]
fn transport_preserves_recovery_hints_without_error_details() {
    for kind in [ErrorKind::TimedOut, ErrorKind::ConnectionReset] {
        let error = std::io::Error::new(kind, "private request details");
        assert_eq!(transport(ureq::Error::Io(error)), kind);
    }
    assert_eq!(
        transport(ureq::Error::HostNotFound),
        ErrorKind::NotConnected
    );
}

#[test]
fn retry_after_accepts_seconds_and_http_dates() {
    let now = std::time::UNIX_EPOCH + Duration::from_secs(10);
    assert_eq!(retry_after("0", now), Some(0));
    assert_eq!(retry_after("Thu, 01 Jan 1970 00:01:00 GMT", now), Some(50));
    for value in [
        "",
        "+1",
        "-1",
        "18446744073709551616",
        "Thu, 01 Jan 1970 00:00:01 GMT",
    ] {
        assert_eq!(retry_after(value, now), None);
    }
}
