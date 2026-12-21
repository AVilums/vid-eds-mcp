use super::*;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

#[test]
fn confirmed_draft_round_trip() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (peer, _) = listener.accept().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let server = std::thread::spawn(move || {
        let mut reader = BufReader::new(peer);
        let mut headers = reader.by_ref().lines().map(Result::unwrap);
        assert_eq!(headers.next().unwrap(), "POST /api/doc/mnv6 HTTP/1.1");
        let headers: Vec<_> = headers.take_while(|line| !line.is_empty()).collect();
        assert!(headers.iter().any(|h| h == "authorization: Bearer dummy"));
        let len = headers
            .iter()
            .find_map(|h| h.strip_prefix("content-length: "))
            .unwrap()
            .parse()
            .unwrap();
        let mut body = vec![0; len];
        reader.read_exact(&mut body).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({
                "Gads":2026,"Ceturksnis":3,"Epasts":"test@example.invalid","Talrunis":"dummy",
                "R1_1":1.25,"R1_2":2,"R1_3":3
            })
        );
        reader
            .get_mut()
            .write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 2\r\nConnection: close\r\n\r\n42")
            .unwrap();
    });
    let eds = Eds {
        settings: Settings {
            key: Some("dummy".into()),
            drafts_enabled: true,
            ..Settings::default()
        },
        http: Client::loopback(tcp),
        previews: Previews::default(),
    };
    let form = || {
        serde_json::from_value(json!({"year":2026,"quarter":3,"email":"test@example.invalid","phone":"dummy","month_1":1.25,"month_2":2,"month_3":3})).unwrap()
    };
    let preview = serde_json::to_value(eds.preview_mnv6_draft(form()).unwrap()).unwrap();
    let id = preview["preview_id"].as_str().unwrap();
    let draft = eds.create_mnv6_draft(form(), id).unwrap();
    assert_eq!(serde_json::to_value(draft).unwrap(), json!({"id":42}));
    assert!(matches!(
        eds.create_mnv6_draft(form(), id),
        Err(Error::InvalidInput(_))
    ));
    server.join().unwrap();
}
