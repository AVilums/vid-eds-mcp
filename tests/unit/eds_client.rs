use super::*;
use crate::config::Settings;
use crate::eds::routes::{DELETE, SUBMIT, VALIDATE};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::Mutex,
    time::Duration,
};

const DISCOVERY: &str = "GET /api/help/docs/default";

struct Peer(BufReader<TcpStream>);

fn loopback(script: impl FnOnce(Peer) + Send + 'static) -> (Client, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (peer, _) = listener.accept().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let server = std::thread::spawn(move || script(Peer(BufReader::new(peer))));
    (Client::loopback(tcp), server)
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
        eds.draft_schemas
            .get()
            .into_iter()
            .flat_map(|slots| slots.values())
            .filter(|slot| slot.get().is_some())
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
    *eds.catalog.lock().unwrap() = Some(Arc::new(
        Catalog::parse(spec.to_string().as_bytes()).unwrap(),
    ));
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

#[test]
#[ignore = "uses the local, untracked VID Swagger snapshot"]
fn audit_snapshot() {
    let spec = std::fs::read("docs/swagger.json").unwrap();
    let catalog = Arc::new(Catalog::parse(&spec).unwrap());
    let eds = Eds::new(Settings {
        drafts_enabled: true,
        validation_enabled: true,
        submission_enabled: true,
        deletion_enabled: true,
        ..Settings::default()
    });
    let missing: Vec<_> = catalog
        .operations
        .keys()
        .filter(|key| {
            let route = crate::eds::Route::parse(key);
            !route.is_read() && !route.action_enabled(&eds)
        })
        .map(String::as_str)
        .collect();

    assert_eq!(
        missing,
        [
            "DELETE /api/auth",
            "POST /api/auth",
            "POST /api/auth/refresh"
        ]
    );
    for key in [VALIDATE, SUBMIT, DELETE] {
        let schema = crate::eds::Route::parse(key)
            .document_action_schema(&catalog)
            .unwrap();
        crate::swagger::validate(&schema, &json!({"id":42})).unwrap();
    }
    *eds.catalog.lock().unwrap() = Some(catalog.clone());
    let mut total = 0;
    let mut warnings = 0;
    for op in catalog
        .operations
        .keys()
        .filter(|op| op.starts_with("POST /api/doc/"))
    {
        let schema = crate::eds::routes::draft_schema(&catalog, op)
            .unwrap_or_else(|_| panic!("unsupported schema {op}"));
        let root = &schema["definitions"][schema["$ref"]
            .as_str()
            .unwrap()
            .trim_start_matches("#/definitions/")];
        let mut data = json!({});
        for k in root["required"].as_array().into_iter().flatten() {
            let name = k.as_str().unwrap();
            let prop = &root["properties"][name];
            data[name] = match name {
                "Epasts" => json!("test@example.invalid"),
                "ParskMen" if prop["type"] == "string" => json!("07"),
                "LikmesDatums" => json!("2026-03-01"),
                "RefundPeriod" => json!({"StartDate":"2025-01-01","EndDate":"2025-12-31"}),
                "PVN4" => json!({"R2":10}),
                "IesniegsanasVeids" => json!(1),
                "TransportRegNum" => json!("AB123"),
                "VaditajaRegNum" => json!("TV-12345"),
                _ => match prop["type"].as_str().unwrap() {
                    "string" => prop["enum"].get(0).cloned().unwrap_or(json!("1")),
                    "integer" => prop.get("minimum").cloned().unwrap_or(json!(2026)),
                    "number" => json!(1),
                    "array" => json!([]),
                    "boolean" => json!(true),
                    _ => panic!("unsupported synthetic input {op} {name}"),
                },
            };
        }
        if op.ends_with("/asprv1") {
            data["PiegadesDokumentaNumurs"] = json!(1);
        }
        let result = eds
            .preview_action(op, &data)
            .unwrap_or_else(|e| panic!("{op} {e}"));
        assert!(result["preview_id"].is_string(), "{op}");
        let warned = schema.get("x-unresolved-required").is_some();
        assert_eq!(result["warning"].is_string(), warned, "{op}");
        warnings += usize::from(warned);
        total += 1;
    }
    assert!(total > 0);
    eprintln!("{total} draft previews, {warnings} with unresolved fields");
}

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
        assert!(Arc::ptr_eq(&first.join().unwrap(), &second.join().unwrap()));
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
        },"definitions":{"Futurev9.Body":{"type":"object"},"Officials.Official":{"properties":{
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
                r#"{"R1_1":1.20,"Rows":[{"Saturs":"private"}]}"#,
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

fn lifecycle(op: &str, scenario: &str) -> Result<Value, Error> {
    let doc = json!({"Id":42,"DokumentaVeids":"MN","DokumentaVersija":"MNv6","Izveidots":"2026-01-01","StatussId":0,"Statuss":"ready","IrBridinajumi":true,"VarIesniegt":true,"VarDzest":true});
    let mut props = json!({"Iesniegts":{"type":"string"}});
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
        "/api/doc/{id}/submit":{"get":{"parameters":params,"responses":{"202":{}}}},
        "/api/doc/mnv6/{id}":{"get":{"parameters":params,"responses":{"200":{"schema":{"$ref":"#/definitions/MNv6.Body"}}}}}
    },"definitions":{"MNv6.Body":{"type":"object"},"Documents.Dokuments":{"properties":props}}});
    let details = "GET /api/doc/42";
    let content = "GET /api/doc/mnv6/42";
    let form = json!({"Saturs":"private","Summa":1});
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
            let path = if op == SUBMIT {
                "GET /api/doc/42/submit"
            } else {
                "DELETE /api/doc/42"
            };
            let code = match scenario {
                "denied" => 403,
                "lost" => 0,
                "timeout" => 408,
                _ if op == SUBMIT => 202,
                _ => 204,
            };
            script.push((path, code, String::new()));
            if code == 202 {
                second["Iesniegts"] = json!("2026-01-02");
                script.push(if scenario == "unavailable" {
                    (details, 403, String::new())
                } else {
                    (details, 200, second.to_string())
                });
            }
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
        catalog: Mutex::new(Some(Arc::new(
            Catalog::parse(spec.to_string().as_bytes()).unwrap(),
        ))),
        ..Eds::new(Settings {
            key: Some("dummy".into()),
            submission_enabled: op == SUBMIT,
            deletion_enabled: op == DELETE,
            ..Settings::default()
        })
    };
    let args = json!({"id":42});
    let other = if op == DELETE { SUBMIT } else { DELETE };
    assert_eq!(eds.preview_action(other, &args).unwrap()["enabled"], false);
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
fn submission_acknowledgement_and_follow_up() {
    assert_eq!(lifecycle(SUBMIT, "ok").unwrap()["pending"], false);
    let pending = lifecycle(SUBMIT, "unavailable").unwrap();
    assert_eq!(pending["request_accepted"], true);
    assert_eq!(pending["pending"], true);
    assert!(pending["follow_up_error"].is_string());
}
#[test]
fn deletion_requires_explicit_success() {
    assert_eq!(lifecycle(DELETE, "ok").unwrap()["deleted"], true);
    assert!(matches!(
        lifecycle(DELETE, "denied"),
        Err(Error::Status(403))
    ));
    assert!(matches!(
        lifecycle(SUBMIT, "timeout"),
        Err(Error::LifecycleUnknown)
    ));
    for op in [DELETE, SUBMIT] {
        assert!(matches!(
            lifecycle(op, "lost"),
            Err(Error::LifecycleUnknown)
        ))
    }
}
#[test]
fn stale_reviews_are_consumed_without_sending() {
    assert!(
        lifecycle(DELETE, "revoked")
            .unwrap_err()
            .to_string()
            .contains("eligible")
    );
    assert!(
        lifecycle(SUBMIT, "changed")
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
    server.join().unwrap();
}

#[test]
fn transport_diagnostics_preserve_unrelated_errors() {
    use io::ErrorKind::*;
    for kind in [TimedOut, WouldBlock] {
        assert!(matches!(
            transport_error(kind, Error::Swagger),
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
fn document_content_limits_apply_after_removing_embedded_files() {
    let (http, server) = loopback(|mut peer| {
        let large = "A".repeat(DEFAULT_JSON_LIMIT);
        for body in [
            json!({"Rows":[{"Saturs":large,"FileContent":large,"Amount":42}]}),
            json!({"Notes":large}),
        ] {
            peer.expect("GET /api/doc?id=42&atgrieztIerakstus=1", None);
            peer.reply(200, r#"[{"Id":42,"DokumentaVersija":"MNv6"}]"#);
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
    assert_eq!(form["content"], json!({"Rows":[{"Amount":42}]}));
    assert!(matches!(eds.get_document_content(42), Err(Error::TooLarge)));
    server.join().unwrap();
}

#[test]
fn validation_requires_a_matching_contract_and_single_use_preview() {
    let eds = Eds::new(Settings {
        validation_enabled: true,
        ..Settings::default()
    });
    let args = json!({"id":42});
    let set_contract = |responses: Value| {
        let spec = json!({"swagger":"2.0","definitions":{},"paths":{
            "/api/doc/{id}/validate":{"get":{
                "parameters":[{"name":"id","in":"path","type":"integer","required":true}],
                "responses":responses
            }}
        }});
        let mut catalog = Catalog::parse(spec.to_string().as_bytes()).unwrap();
        if responses.is_null() {
            catalog.operations.remove(VALIDATE);
        }
        *eds.catalog.lock().unwrap() = Some(Arc::new(catalog));
    };
    for invalid in [Value::Null, json!({"200":{}})] {
        set_contract(invalid);
        assert!(matches!(
            eds.preview_action(VALIDATE, &args),
            Err(Error::Swagger)
        ));
    }
    set_contract(json!({"202":{}}));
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
