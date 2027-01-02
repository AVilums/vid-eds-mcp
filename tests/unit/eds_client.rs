use super::*;
use crate::config::Settings;
use crate::eds::routes::{DELETE, VALIDATE};
use crate::http::Client;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

const DISCOVERY: &str = "GET /api/help/docs/default";

struct Peer(BufReader<TcpStream>);

fn loopback(script: impl FnOnce(Peer) + Send + 'static) -> (Client, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = Client::loopback(listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (peer, _) = listener.accept().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        script(Peer(BufReader::new(peer)))
    });
    (client, server)
}

impl Peer {
    fn expect(&mut self, request: &str, payload: Option<&Value>) {
        let mut lines = self.0.by_ref().lines().map(Result::unwrap);
        assert_eq!(lines.next().unwrap(), format!("{request} HTTP/1.1"));
        let mut auth = Vec::new();
        let mut length = 0;
        for line in lines.take_while(|line| !line.is_empty()) {
            let (name, value) = line.split_once(':').unwrap();
            if name.eq_ignore_ascii_case("authorization") {
                auth.push(value.trim().to_owned());
            } else if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap();
            }
        }
        if request == DISCOVERY {
            assert!(auth.is_empty());
        } else {
            assert_eq!(auth, ["Bearer dummy"]);
        }
        if let Some(expected) = payload {
            let mut body = vec![0; length];
            self.0.read_exact(&mut body).unwrap();
            assert_eq!(&serde_json::from_slice::<Value>(&body).unwrap(), expected);
        } else {
            assert_eq!(length, 0);
        }
    }

    fn reply(&mut self, status: u16, body: &str) {
        write!(
            self.0.get_mut(),
            "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    }
}

#[test]
fn status_checks_document_states_without_discovery() {
    let (http, server) = loopback(|mut peer| {
        peer.expect("GET /api/doc/states", None);
        peer.reply(
            200,
            r#"[{"Key":1,"Value":"Kļūdains"},{"key":5,"value":"Iesniegts"}]"#,
        );
        peer.expect("GET /api/doc/states", None);
        peer.reply(200, "[{}]");
    });
    let eds = Eds {
        http,
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            ..Settings::default()
        })
    };
    assert_eq!(eds.document_state_count().unwrap(), 2);
    assert!(matches!(
        eds.document_state_count(),
        Err(Error::InvalidResponse)
    ));
    server.join().unwrap();
}

#[test]
fn confirmed_draft_round_trip() {
    let form = json!({"Gads":2026,"Ceturksnis":3,"Epasts":"test@example.invalid","Talrunis":"dummy","R1_1":1.25,"R1_2":2,"R1_3":3});
    let op = "POST /api/doc/mnv6";
    let expected = form.clone();
    let (http, server) = loopback(move |mut peer| {
        let spec=json!({"swagger":"2.0","paths":{"/api/doc/mnv6":{"post":{
          "parameters":[{"in":"body","required":true,"schema":{"$ref":"#/definitions/MNv6.MNv6Model"}}],
          "responses":{"201":{"schema":{"type":"integer"}}}
        }}},"definitions":{"MNv6.MNv6Model":{"type":"object","required":["Gads","Epasts","Talrunis","MissingField"],"properties":{
          "Gads":{"type":"integer"},"Epasts":{"type":"string"},"Talrunis":{"type":"string"},
          "Ceturksnis":{"type":"integer"},"R1_1":{"type":"number"},"R1_2":{"type":"number"},"R1_3":{"type":"number"}
        }}}}).to_string();
        peer.expect(DISCOVERY, None);
        peer.reply(200, &spec);
        peer.expect(op, Some(&expected));
        peer.reply(201, "42");
    });
    let eds = Eds {
        settings: Settings {
            key: Some("dummy".into()),
            drafts_enabled: true,
            ..Settings::default()
        },
        http,
        ..Eds::new(Settings::default())
    };
    let cached = || {
        eds.catalog
            .get()
            .into_iter()
            .flat_map(|catalog| catalog.operations.values())
            .filter(|op| op.input_schema.get().is_some())
            .count()
    };
    assert_eq!(cached(), 0);
    let preview = eds.preview_action(op, &form).unwrap();
    assert_eq!(cached(), 1);
    assert!(preview["warning"].is_string());
    assert!(!preview.to_string().contains("example.invalid"));
    let id = preview["preview_id"].as_str().unwrap();
    let mut changed = form.clone();
    changed["R1_1"] = json!(1.26);
    assert!(eds.execute_action(op, &changed, id, true).is_err());
    assert!(eds.execute_action(op, &form, id, false).is_err());
    assert!(
        eds.execute_action("POST /api/doc/mnv7", &form, id, true)
            .is_err()
    );
    let draft = eds.execute_action(op, &form, id, true).unwrap();
    assert_eq!(draft, json!({"operation":op,"id":42}));
    assert_eq!(cached(), 1);
    assert!(eds.execute_action(op, &form, id, true).is_err());
    server.join().unwrap();
}

#[test]
fn unresolved_fields_warn_but_still_require_a_matching_preview() {
    let spec = json!({"swagger":"2.0","paths":{"/api/doc/futurev9":{"post":{
        "parameters":[{"in":"body","required":true,"schema":{"$ref":"#/definitions/Futurev9.Model"}}],
        "responses":{"201":{"schema":{"type":"integer"}}}
    }}},"definitions":{"Futurev9.Model":{"type":"object","required":["Absent"],"properties":{"Gads":{"type":"integer"}}}}});
    let eds = Eds::new(Settings {
        drafts_enabled: true,
        ..Settings::default()
    });
    eds.catalog
        .get_or_init(|| Catalog::parse(spec.to_string().as_bytes()).unwrap());
    let op = "POST /api/doc/futurev9";
    let input = json!({"Gads":2026});
    let preview = eds.preview_action(op, &input).unwrap();
    assert_eq!(preview["enabled"], true);
    assert!(preview["warning"].is_string());
    let token = preview["preview_id"].as_str().unwrap();
    assert_eq!(
        preview["unresolved_required"],
        json!(["Futurev9.Model.Absent"])
    );
    assert!(
        matches!(eds.execute_action(op,&input,"fake",true),Err(Error::InvalidInput(message)) if message.contains("Preview"))
    );
    assert!(matches!(
        eds.execute_action(op, &input, token, true),
        Err(Error::MissingKey)
    ));
    assert!(eds.preview_action(op, &json!({"Absent":1})).is_err());
    assert!(
        eds.preview_action("POST /api/doc/futurev10", &input)
            .is_err()
    );
}

#[path = "snapshot.rs"]
mod snapshot;

#[test]
fn discovery_retries_after_invalid_json_and_shares_success() {
    let (http, server) = loopback(|mut peer| {
        for body in [
            "invalid",
            r#"{"swagger":"2.0","paths":{"/api/doc":{"get":{}}},"definitions":{}}"#,
        ] {
            peer.expect(DISCOVERY, None);
            peer.reply(200, body);
        }
    });
    let eds = Eds {
        http,
        ..Eds::new(Settings::default())
    };
    assert!(matches!(eds.catalog(), Err(Error::Swagger)));
    std::thread::scope(|scope| {
        let first = scope.spawn(|| eds.catalog().unwrap());
        let second = scope.spawn(|| eds.catalog().unwrap());
        assert!(std::ptr::eq(first.join().unwrap(), second.join().unwrap()));
    });
    server.join().unwrap();
}

#[test]
fn native_read_round_trip_filters_personal_data_and_caches_spec() {
    let (http, server) = loopback(|mut peer| {
        let spec=json!({"swagger":"2.0","paths":{
          "/api/officials":{"get":{"parameters":[
            {"name":"aktuals","in":"query","type":"boolean","required":false},
            {"name":"vardsUzvards","in":"query","type":"string","required":false},
            {"name":"atgrieztIerakstus","in":"query","type":"integer","required":false},
            {"name":"izlaistIerakstus","in":"query","type":"integer","required":false}
          ],"responses":{"200":{"schema":{"type":"array","items":{"$ref":"#/definitions/Officials.Official"}}}}}},
          "/api/doc/futurev9/{id}":{"get":{"parameters":[{"name":"id","type":"integer","required":true,"in":"path"}],"responses":{"200":{"schema":{"$ref":"#/definitions/Futurev9.Body"}}}}}
        },"definitions":{"Futurev9.Body":{"type":"object","properties":{"Id":{"type":"integer"},"R1_1":{"type":"number"}}},"Officials.Official":{"properties":{
            "VardsUzvards":{"type":"string"},"AmataKods":{"type":"string"},"AmataNosaukums":{"type":"string"},
            "DatumsNo":{"type":"string"},"PersonasKods":{"type":"string"}
        }}}}).to_string();
        for (route, body) in [
            (DISCOVERY, spec.as_str()),
            (
                "GET /api/officials?aktuals=false&atgrieztIerakstus=1&izlaistIerakstus=0&vardsUzvards=A%26B",
                r#"[{"VardsUzvards":"Example","AmataKods":"01","AmataNosaukums":"Other","DatumsNo":"2024-01-01","PersonasKods":"private"}]"#,
            ),
            (
                "GET /api/doc/futurev9/42",
                r#"{"Id":42,"R1_1":1.20,"Rows":[{"Saturs":"private"}]}"#,
            ),
        ] {
            peer.expect(route, None);
            peer.reply(200, body);
        }
    });
    let eds = Eds {
        http,
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            ..Settings::default()
        })
    };
    let result = eds
        .read(
            "GET /api/officials",
            json!({"vardsUzvards":"A&B","aktuals":false,"atgrieztIerakstus":1}),
        )
        .unwrap();
    assert_eq!(result["next_offset"], 1);
    assert_eq!(result["data"][0]["AmataKods"], "01");
    assert!(!result.to_string().contains("private"));
    let form = eds
        .read("GET /api/doc/futurev9/{id}", json!({"id":42}))
        .unwrap();
    assert_eq!(form["R1_1"].to_string(), "1.20");
    assert!(!form.to_string().contains("private"));
    server.join().unwrap();
}

fn document_fixture() -> (Value, Value) {
    let doc = json!({"Id":42,"DokumentaVeids":"MN","DokumentaVersija":"MNv6","Izveidots":"2026-01-01","StatussId":0,"Statuss":"ready","IrBridinajumi":true,"VarIesniegt":true,"VarDzest":true});
    let mut props = json!({});
    for (name, value) in doc.as_object().unwrap() {
        let kind = match value {
            Value::String(_) => "string",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "integer",
            _ => panic!("unexpected fixture field {name}"),
        };
        props[name] = json!({"type":kind});
    }
    let params =
        json!([{"name":"id","in":"path","type":"integer","format":"int32","required":true}]);
    let spec = json!({"swagger":"2.0","paths":{
        "/api/doc/{id}":{"get":{"parameters":params,"responses":{"200":{"schema":{"$ref":"#/definitions/Documents.Dokuments"}}}},"delete":{"parameters":params,"responses":{"204":{}}}},
        "/api/doc/{id}/validate":{"get":{"parameters":params,"responses":{"202":{}}}},
        "/api/doc/mnv6/{id}":{"get":{"parameters":params,"responses":{"200":{"schema":{"$ref":"#/definitions/MNv6.Body"}}}}}
    },"definitions":{"MNv6.Body":{"type":"object","properties":{
        "Id":{"type":"integer"},"Notes":{"type":"string"},
        "Rows":{"type":"array","items":{"$ref":"#/definitions/MNv6.Row"}}
    }},"MNv6.Row":{"properties":{"Saturs":{"type":"string","format":"byte"},"FileContent":{"type":"string"},"Amount":{"type":"number"}}},"Documents.Dokuments":{"properties":props}}});
    (doc, spec)
}

fn deletion(scenario: &str) -> Result<Value, Error> {
    let (doc, spec) = document_fixture();
    let details = "GET /api/doc/42";
    let content = "GET /api/doc/mnv6/42";
    let form = json!({"Id":42,"Saturs":"private","Summa":1});
    let mut second = doc.clone();
    if scenario == "revoked" {
        second["VarDzest"] = json!(false)
    }
    let mut script = vec![
        (details, 200, doc.to_string()),
        (content, 200, form.to_string()),
        (details, 200, second.to_string()),
    ];
    if scenario != "revoked" {
        let mut current = form.clone();
        if scenario == "changed" {
            current["Saturs"] = json!("edited")
        }
        script.push((content, 200, current.to_string()));
        if scenario != "changed" {
            let code = match scenario {
                "denied" => 403,
                "lost" => 0,
                "timeout" => 408,
                "accepted" => 202,
                _ => 204,
            };
            script.push(("DELETE /api/doc/42", code, String::new()));
        }
    }
    let (http, server) = loopback(move |mut peer| {
        for (request, status, body) in script {
            peer.expect(request, None);
            if status == 0 {
                return;
            }
            peer.reply(status, &body);
        }
    });
    let eds = Eds {
        http,
        catalog: Catalog::parse(spec.to_string().as_bytes()).unwrap().into(),
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            deletion_enabled: true,
            ..Settings::default()
        })
    };
    let args = json!({"id":42});
    let op = DELETE;
    let preview = eds.preview_action(op, &args).unwrap();
    assert_eq!(preview["summary"]["IrBridinajumi"], true);
    assert!(!preview.to_string().contains("private"));
    let token = preview["preview_id"].as_str().unwrap();
    assert!(eds.execute_action(op, &args, token, false).is_err());
    let result = eds.execute_action(op, &args, token, true);
    assert!(
        eds.execute_action(op, &args, token, true)
            .unwrap_err()
            .to_string()
            .contains("used")
    );
    server.join().unwrap();
    result
}

#[test]
fn deletion_requires_explicit_success() {
    assert_eq!(deletion("ok").unwrap()["deleted"], true);
    assert!(matches!(deletion("denied"), Err(Error::Status(403))));
    for scenario in ["lost", "timeout", "accepted"] {
        assert!(matches!(deletion(scenario), Err(Error::DeletionUnknown)));
    }
}

#[test]
fn stale_reviews_are_consumed_without_sending() {
    assert!(
        deletion("revoked")
            .unwrap_err()
            .to_string()
            .contains("eligible")
    );
    assert!(
        deletion("changed")
            .unwrap_err()
            .to_string()
            .contains("changed")
    );
}

#[test]
fn status_errors_give_safe_access_guidance() {
    let (http, server) = loopback(|mut peer| {
        for code in [401, 403, 500] {
            peer.expect("GET /api/doc/states", None);
            peer.reply(code, "private response");
        }
    });
    let eds = Eds {
        http,
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            ..Settings::default()
        })
    };
    for (code, hint) in [
        (401, "VID_EDS_KEY"),
        (403, "permissions"),
        (500, "HTTP 500"),
    ] {
        let message = eds.document_state_count().unwrap_err().to_string();
        assert!(message.starts_with(&format!("EDS returned HTTP {code}")));
        if code == 500 {
            assert_eq!(message, "EDS returned HTTP 500");
        } else {
            assert!(message.contains(hint));
        }
        assert!(!message.contains("private") && !message.contains("dummy"));
    }
    server.join().unwrap();
}

#[test]
fn rate_limits_preserve_only_unambiguous_delays() {
    let (http, server) = loopback(|mut peer| {
        for (request, headers) in [
            (DISCOVERY, "rEtRy-AfTeR: 60\r\n"),
            ("GET /api/doc/states", "Retry-After: 1\r\n"),
            ("GET /api/doc/states", ""),
            ("GET /api/doc/states", "Retry-After: private\r\n"),
            (
                "GET /api/doc/states",
                "Retry-After: 2\r\nRetry-After: 3\r\n",
            ),
            (
                "GET /api/doc?id=42&atgrieztIerakstus=1",
                "Retry-After: 30\r\n",
            ),
        ] {
            peer.expect(request, None);
            write!(
                peer.0.get_mut(),
                "HTTP/1.1 429 Too Many Requests\r\n{headers}Content-Length: 7\r\n\r\nprivate"
            )
            .unwrap();
        }
    });
    let eds = Eds {
        http,
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            ..Settings::default()
        })
    };
    assert!(matches!(eds.catalog(), Err(Error::RateLimited(Some(60)))));
    assert_eq!(
        eds.document_state_count().unwrap_err().to_string(),
        "EDS rate limit reached (HTTP 429). Wait 1 second before retrying."
    );
    for _ in 0..3 {
        assert_eq!(
            eds.document_state_count().unwrap_err().to_string(),
            "EDS rate limit reached (HTTP 429). Try again later."
        );
    }
    let mut details = json!({"Id":42});
    assert!(matches!(
        eds.complete_document_details(42, &mut details),
        Err(Error::RateLimited(Some(30)))
    ));
    server.join().unwrap();
}

#[test]
fn transport_diagnostics_preserve_unrelated_errors() {
    use io::ErrorKind::*;
    for kind in [TimedOut, WouldBlock] {
        assert!(matches!(
            transport_error(kind, Error::Swagger),
            Error::DiscoveryTimeout
        ));
        assert!(matches!(
            transport_error(kind, Error::Request),
            Error::Timeout
        ));
    }
    for kind in [
        ConnectionRefused,
        ConnectionReset,
        BrokenPipe,
        NetworkUnreachable,
    ] {
        assert!(matches!(
            transport_error(kind, Error::Request),
            Error::Connection
        ));
    }
    assert!(matches!(
        transport_error(FileTooLarge, Error::Request),
        Error::TooLarge
    ));
    assert!(matches!(
        transport_error(InvalidData, Error::Swagger),
        Error::Swagger
    ));
    assert!(matches!(
        transport_error(InvalidInput, Error::Request),
        Error::Request
    ));
}

#[test]
fn wrong_or_missing_form_id_blocks_content_attachments_and_deletion() {
    let (doc, spec) = document_fixture();
    let (http, server) = loopback(move |mut peer| {
        let path = "GET /api/doc/mnv6/42";
        for body in [r#"{"Id":43}"#, r#"{"Id":"42"}"#, r#"{"Notes":"private"}"#] {
            peer.expect(path, None);
            peer.reply(200, body);
        }
        peer.expect("GET /api/doc?id=42&atgrieztIerakstus=1", None);
        peer.reply(200, r#"[{"Id":42,"DokumentaVersija":"MNv6"}]"#);
        peer.expect(path, None);
        peer.reply(200, r#"{"Id":43}"#);
        peer.expect("GET /api/doc/42", None);
        peer.reply(200, &doc.to_string());
        peer.expect(path, None);
        peer.reply(200, r#"{"Id":43}"#);
    });
    let eds = Eds {
        http,
        catalog: Catalog::parse(spec.to_string().as_bytes()).unwrap().into(),
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            deletion_enabled: true,
            ..Settings::default()
        })
    };
    for _ in 0..3 {
        assert!(matches!(
            eds.read("GET /api/doc/mnv6/{id}", json!({"id":42})),
            Err(Error::InvalidResponse)
        ));
    }
    assert!(matches!(
        eds.list_document_attachments(42),
        Err(Error::InvalidResponse)
    ));
    assert!(matches!(
        eds.preview_action(DELETE, &json!({"id":42})),
        Err(Error::InvalidResponse)
    ));
    server.join().unwrap();
}

#[test]
fn document_content_limits_apply_after_removing_embedded_files() {
    let (http, server) = loopback(|mut peer| {
        let large = "A".repeat(DEFAULT_JSON_LIMIT);
        for (index, body) in [
            json!({"Id":42,"Rows":[{"Saturs":large,"FileContent":large,"Amount":42}]}),
            json!({"Id":42,"Notes":large}),
        ]
        .into_iter()
        .enumerate()
        {
            peer.expect("GET /api/doc?id=42&atgrieztIerakstus=1", None);
            peer.reply(200, r#"[{"Id":42,"DokumentaVersija":"MNv6"}]"#);
            if index == 0 {
                peer.expect(DISCOVERY, None);
                peer.reply(200, &document_fixture().1.to_string());
            }
            peer.expect("GET /api/doc/mnv6/42", None);
            peer.reply(200, &body.to_string());
        }
    });
    let eds = Eds {
        http,
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            ..Settings::default()
        })
    };
    let form = eds.get_document_content(42).unwrap();
    assert_eq!(form["content"], json!({"Id":42,"Rows":[{"Amount":42}]}));
    assert!(matches!(eds.get_document_content(42), Err(Error::TooLarge)));
    server.join().unwrap();
}

#[test]
fn validation_requires_a_matching_contract_and_single_use_preview() {
    let args = json!({"id":42});
    let with_contract = |responses: Value| {
        let (_, mut spec) = document_fixture();
        spec["paths"]["/api/doc/{id}/validate"]["get"]["responses"] = responses.clone();
        let mut catalog = Catalog::parse(spec.to_string().as_bytes()).unwrap();
        if responses.is_null() {
            catalog.operations.remove(VALIDATE);
        }
        Eds {
            catalog: catalog.into(),
            ..Eds::new(Settings {
                validation_enabled: true,
                ..Default::default()
            })
        }
    };
    for invalid in [Value::Null, json!({"200":{}})] {
        assert!(matches!(
            with_contract(invalid).preview_action(VALIDATE, &args),
            Err(Error::Swagger)
        ));
    }
    let eds = with_contract(json!({"202":{}}));
    let preview = eds.preview_action(VALIDATE, &args).unwrap();
    let token = preview["preview_id"].as_str().unwrap();
    for (id, confirm, expected) in [
        (42, false, "Confirm"),
        (43, true, "changed"),
        (42, true, "VID_EDS_KEY"),
        (42, true, "used"),
    ] {
        let error = eds
            .execute_action(VALIDATE, &json!({"id":id}), token, confirm)
            .unwrap_err();
        assert!(error.to_string().contains(expected));
    }
}

fn validation(document_id: i32, status: u16) -> Result<Value, Error> {
    let (http, server) = loopback(move |mut peer| {
        let (mut doc, spec) = document_fixture();
        doc["Id"] = json!(document_id);
        peer.expect(DISCOVERY, None);
        peer.reply(200, &spec.to_string());
        peer.expect("GET /api/doc/42", None);
        peer.reply(200, &doc.to_string());
        if document_id == 42 {
            peer.expect("GET /api/doc/42/validate", None);
            peer.reply(status, "");
        }
        // The client must close without polling or replaying the action.
        assert!(peer.0.fill_buf().unwrap().is_empty());
    });
    let eds = Eds {
        http,
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            validation_enabled: true,
            ..Settings::default()
        })
    };
    let args = json!({"id":42});
    let preview = eds.preview_action(VALIDATE, &args).unwrap();
    let token = preview["preview_id"].as_str().unwrap();
    let result = eds.execute_action(VALIDATE, &args, token, true);
    assert!(eds.execute_action(VALIDATE, &args, token, true).is_err());
    drop(eds);
    server.join().unwrap();
    result
}

#[test]
fn validation_returns_a_read_without_guessing_job_completion() {
    let result = validation(42, 202).unwrap();
    assert_eq!(
        result,
        json!({
            "id":42, "operation":VALIDATE, "request_accepted":true, "pending":true,
            "follow_up":{"operation":"GET /api/doc/{id}","input":{"id":42}}
        })
    );
}

#[test]
fn validation_requires_matching_details_and_explicit_acceptance() {
    assert!(matches!(validation(43, 202), Err(Error::InvalidResponse)));
    assert!(matches!(validation(42, 403), Err(Error::Status(403))));
    for code in [200, 204, 500] {
        assert!(matches!(
            validation(42, code),
            Err(Error::ValidationUnknown)
        ));
    }
}

#[test]
fn unsupported_versions_direct_both_helpers_to_metadata() {
    let (http, server) = loopback(|mut peer| {
        for version in ["DokIINGDv12", "DokANGv1"] {
            peer.expect("GET /api/doc?id=42&atgrieztIerakstus=1", None);
            peer.reply(
                200,
                &json!([{"Id":42,"DokumentaVersija":version}]).to_string(),
            );
        }
    });
    let (_, spec) = document_fixture();
    let eds = Eds {
        http,
        catalog: Catalog::parse(spec.to_string().as_bytes()).unwrap().into(),
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            ..Default::default()
        })
    };
    for error in [
        eds.get_document_content(42).err().unwrap(),
        eds.list_document_attachments(42).err().unwrap(),
    ] {
        let message = error.to_string();
        assert!(message.contains("GET /api/doc/{id}"));
        assert!(!message.contains("Retry discovery"));
    }
    server.join().unwrap();
}

#[test]
fn direct_and_local_reads_reject_mismatched_form_models_before_downloading() {
    let (http, server) = loopback(|mut peer| {
        let (_, mut spec) = document_fixture();
        spec["paths"]["/api/doc/mnv6/{id}"]["get"]["responses"]["200"]["schema"]["$ref"] =
            json!("#/definitions/Other.Body");
        spec["definitions"]["Other.Body"] = json!({"type":"object"});
        for index in 0..3 {
            peer.expect("GET /api/doc?id=42&atgrieztIerakstus=1", None);
            peer.reply(200, r#"[{"Id":42,"DokumentaVersija":"MNv6"}]"#);
            if index == 0 {
                peer.expect(DISCOVERY, None);
                peer.reply(200, &spec.to_string());
            }
        }
        assert!(peer.0.fill_buf().unwrap().is_empty());
    });
    let eds = Eds {
        http,
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            ..Default::default()
        })
    };
    assert!(matches!(eds.get_document_content(42), Err(Error::Swagger)));
    assert!(matches!(
        eds.list_document_attachments(42),
        Err(Error::Swagger)
    ));
    assert!(matches!(
        eds.get_document_attachment(42, &"a".repeat(43)),
        Err(Error::Swagger)
    ));
    for _ in 0..2 {
        assert!(matches!(
            eds.read("GET /api/doc/mnv6/{id}", json!({"id":42})),
            Err(Error::Swagger)
        ));
    }
    drop(eds);
    server.join().unwrap();
}

#[test]
fn cached_schemas_do_not_grant_action_access() {
    let (_, spec) = document_fixture();
    let mut eds = Eds {
        catalog: Catalog::parse(spec.to_string().as_bytes()).unwrap().into(),
        ..Eds::new(Settings::default())
    };
    for enabled in [true, false, true] {
        eds.settings.validation_enabled = enabled;
        let catalog = eds.catalog().unwrap();
        let op = &catalog.operations[VALIDATE];
        assert_eq!(catalog.access(&eds, VALIDATE, op), ("action", enabled));
        assert!(op.input_schema.get().unwrap().is_some());
        let preview = eds.preview_action(VALIDATE, &json!({"id":42})).unwrap();
        assert_eq!(preview["preview_id"].is_string(), enabled);
    }
}
