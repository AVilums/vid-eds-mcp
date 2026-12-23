use super::*;

#[test]
fn separates_public_and_authenticated_requests() {
    let client = Client::new("eds.vid.gov.lv");
    let public = client
        .request("/api/help/docs/default", None, Method::Get)
        .unwrap();
    assert!(!public.contains("authorization:"));
    let private = client
        .request("/api/doc/states", Some("dummy"), Method::Get)
        .unwrap();
    assert!(private.starts_with("GET /api/doc/states HTTP/1.1\r\nhost: eds.vid.gov.lv\r\n"));
    assert!(private.ends_with("authorization: Bearer dummy\r\n\r\n"));
    assert!(
        client
            .request("/api/doc", Some("invalid\nkey"), Method::Get)
            .is_err()
    );
    assert!(client.request("/api/doc\r\n", None, Method::Get).is_err());
}

#[test]
fn post_frames_json_by_byte_length() {
    let body = r#"{"name":"Ā"}"#;
    let request = Client::new("eds.vid.gov.lv")
        .request("/api/doc/mnv6", Some("dummy"), Method::Post(body))
        .unwrap();
    assert!(request.starts_with("POST /api/doc/mnv6 HTTP/1.1\r\n"));
    assert!(request.ends_with(&format!("authorization: Bearer dummy\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",body.len())));
}

impl Client {
    pub(crate) fn loopback(tcp: TcpStream) -> Self {
        let client = Self::new("test.invalid");
        let now = Instant::now();
        let conn = Conn {
            tcp,
            tls: None,
            until: now,
        };
        client
            .idle
            .lock()
            .unwrap()
            .push((now, BufReader::new(conn)));
        client
    }
}

#[test]
fn response_framing_distinguishes_empty_from_close_delimited() {
    fn response(headers_and_body: &str) -> io::Result<(Reply, bool)> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let tcp = TcpStream::connect(listener.local_addr()?)?;
        let (mut peer, _) = listener.accept()?;
        write!(peer, "HTTP/1.1 {headers_and_body}")?;
        peer.shutdown(std::net::Shutdown::Write)?;
        let until = Instant::now() + Duration::from_secs(2);
        let mut conn = BufReader::new(Conn {
            tcp,
            tls: None,
            until,
        });
        exchange(&mut conn, until, "", 3)
    }

    for (wire, expected, reusable) in [
        ("200 OK\r\n\r\nabc", "abc", false),
        ("200 OK\r\nContent-Length: 0\r\n\r\n", "", true),
        ("204 No Content\r\n\r\n", "", true),
        ("304 Not Modified\r\nContent-Length: 30\r\n\r\n", "", true),
        (
            "200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n",
            "abc",
            true,
        ),
    ] {
        let (reply, keep) = response(wire).unwrap();
        assert_eq!(reply.body, expected.as_bytes());
        assert_eq!(keep, reusable);
    }
    for wire in [
        "200 OK\r\n\r\nabcd",
        "200 OK\r\nContent-Length: 4\r\n\r\nabcd",
        "200 OK\r\nContent-Length: 0\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
    ] {
        assert!(response(wire).is_err());
    }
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
