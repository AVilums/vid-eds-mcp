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
