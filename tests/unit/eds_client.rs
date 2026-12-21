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
        let spec=json!({"swagger":"2.0","paths":{"/api/doc/mnv6":{"post":{
          "parameters":[{"in":"body","required":true,"schema":{"$ref":"#/definitions/MNv6.MNv6Model"}}],
          "responses":{"201":{"schema":{"type":"integer"}}}
        }}},"definitions":{"MNv6.MNv6Model":{"type":"object","required":["Gads","Epasts","Talrunis"],"properties":{
          "Gads":{"type":"integer"},"Epasts":{"type":"string"},"Talrunis":{"type":"string"},
          "Ceturksnis":{"type":"integer"},"R1_1":{"type":"number"},"R1_2":{"type":"number"},"R1_3":{"type":"number"}
        }}}}).to_string();
        let public: Vec<_> = reader
            .by_ref()
            .lines()
            .map(Result::unwrap)
            .take_while(|l| !l.is_empty())
            .collect();
        assert_eq!(public[0], "GET /api/help/docs/default HTTP/1.1");
        assert!(
            !public
                .iter()
                .any(|l| l.to_lowercase().starts_with("authorization:"))
        );
        write!(
            reader.get_mut(),
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
            spec.len(),
            spec
        )
        .unwrap();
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
        ..Eds::new(Settings::default())
    };
    let form = json!({"Gads":2026,"Ceturksnis":3,"Epasts":"test@example.invalid","Talrunis":"dummy","R1_1":1.25,"R1_2":2,"R1_3":3});
    let op = "POST /api/doc/mnv6";
    let cached = || {
        eds.draft_schemas
            .values()
            .filter(|slot| slot.get().is_some())
            .count()
    };
    assert_eq!(cached(), 0);
    let preview = eds.preview_action(op, &form).unwrap();
    assert_eq!(cached(), 1);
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
fn missing_required_property_disables_creation_even_with_a_token() {
    let spec = json!({"swagger":"2.0","paths":{"/api/doc/mmkv1":{"post":{
        "parameters":[{"in":"body","required":true,"schema":{"$ref":"#/definitions/MMKv1.Model"}}],
        "responses":{"201":{"schema":{"type":"integer"}}}
    }}},"definitions":{"MMKv1.Model":{"type":"object","required":["Absent"],"properties":{"Gads":{"type":"integer"}}}}});
    let eds = Eds::new(Settings {
        drafts_enabled: true,
        ..Settings::default()
    });
    *eds.catalog.lock().unwrap() = Some(Arc::new(
        Catalog::parse(spec.to_string().as_bytes()).unwrap(),
    ));
    let op = "POST /api/doc/mmkv1";
    let input = json!({"Gads":2026});
    let preview = eds.preview_action(op, &input).unwrap();
    assert_eq!(preview["enabled"], false);
    assert!(preview["preview_id"].is_null());
    assert_eq!(
        preview["unresolved_required"],
        json!(["MMKv1.Model.Absent"])
    );
    assert!(
        matches!(eds.execute_action(op,&input,"fake",true),Err(Error::InvalidInput(message)) if message.contains("definitions"))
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
    assert_eq!(catalog.operations.len(), 165);
    assert_eq!(
        missing,
        [
            "DELETE /api/auth",
            "POST /api/auth",
            "POST /api/auth/refresh"
        ]
    );
    for (key, status) in [(SUBMIT, "202"), (DELETE, "204")] {
        let op = &catalog.operations[key];
        assert!(op["responses"][status].is_object());
        let schema = crate::eds::reads::schema(key, op).unwrap();
        crate::swagger::validate(&schema, &json!({"id":42})).unwrap();
    }
    *eds.catalog.lock().unwrap() = Some(catalog.clone());
    let mut total = 0;
    let mut blocked = Vec::new();
    for op in catalog
        .operations
        .keys()
        .filter(|op| op.starts_with("POST /api/doc/"))
    {
        let schema = crate::eds::forms::draft_schema(&catalog, op)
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
                _ if prop["format"] == "local-date-time" => json!("2025-01-01T10:00:00"),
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
        if root["properties"]["Datums"]["format"] == "calendar-date" {
            data["Datums"] = json!("2024-02-29T00:00:00");
            let dated = eds.preview_action(op, &data).unwrap();
            assert_eq!(dated["enabled"], true, "{op}");
            assert_eq!(dated["summary"]["Datums"], data["Datums"]);
            data.as_object_mut().unwrap().remove("Datums");
            data["Gads"] = json!(2024);
            data["Menesis"] = json!(2);
        }
        if op.ends_with("/uinniv2") {
            data["ParskGads"] = json!(2025);
            data["ParskMen"] = json!("07");
        }
        if op.contains("/pfpiskv") {
            data["ParskMen"] = json!(0);
        }
        if op.ends_with("/pvnv7") || op.ends_with("/pvnv6") {
            data["ParskCeturksnis"] = json!(2)
        }
        if op.ends_with("/asprv1") {
            data["PiegadesDokumentaNumurs"] = json!(1)
        }
        let mut bad = data.clone();
        match op.rsplit('/').next().unwrap() {
            "pvnav2" => bad["RefundPeriod"]["EndDate"] = json!("2024-12-31"),
            "pvngv2" => bad["PVN4"]["R1"] = json!(5),
            "uinniv2" => {
                let range = json!({"Epasts":"test@example.invalid","TaksNo":"2025-01-01","TaksLidz":"2025-02-01"});
                assert_eq!(eds.preview_action(op, &range).unwrap()["enabled"], true);
                bad = range;
                bad["TaksLidz"] = json!("2024-12-01");
            }
            "aniav3" => bad["PrecuGrupas"] = json!(""),
            "tsrnv1" => bad["DarbaBeigsanasDatumsArLaiku"] = json!("2025-01-01T09:00:00"),
            _ => {}
        }
        if bad != data {
            assert!(eds.preview_action(op, &bad).is_err(), "{op}");
        }
        let result = eds
            .preview_action(op, &data)
            .unwrap_or_else(|e| panic!("{op} {e}"));
        if !result["enabled"].as_bool().unwrap() {
            assert!(result["preview_id"].is_null());
            blocked.push(op);
        } else {
            assert!(result["preview_id"].is_string())
        }
        total += 1;
    }
    eprintln!("{total} previews, {} blocked: {blocked:?}", blocked.len());
    assert_eq!(total, 73);
    assert!(blocked.is_empty());
}

#[test]
fn discovery_retries_after_invalid_json_and_shares_success() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (peer, _) = listener.accept().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let server = std::thread::spawn(move || {
        let mut reader = BufReader::new(peer);
        for body in [
            "invalid",
            r#"{"swagger":"2.0","paths":{"/api/doc":{"get":{}}},"definitions":{}}"#,
        ] {
            let headers: Vec<_> = reader
                .by_ref()
                .lines()
                .map(Result::unwrap)
                .take_while(|l| !l.is_empty())
                .collect();
            assert_eq!(headers[0], "GET /api/help/docs/default HTTP/1.1");
            assert!(
                !headers
                    .iter()
                    .any(|h| h.to_lowercase().starts_with("authorization:"))
            );
            write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let eds = Eds {
        http: Client::loopback(tcp),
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
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (peer, _) = listener.accept().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let server = std::thread::spawn(move || {
        let mut reader = BufReader::new(peer);
        let spec=json!({"swagger":"2.0","paths":{
          "/api/officials":{"get":{"parameters":[
            {"name":"aktuals","in":"query","type":"boolean","required":false},
            {"name":"vardsUzvards","in":"query","type":"string","required":false},
            {"name":"atgrieztIerakstus","in":"query","type":"integer","required":false},
            {"name":"izlaistIerakstus","in":"query","type":"integer","required":false}
          ],"responses":{"200":{"schema":{"type":"array","items":{"$ref":"#/definitions/Officials.Official"}}}}}},
          "/api/doc/mnv6/{id}":{"get":{"parameters":[{"name":"id","type":"integer","required":true,"in":"path"}]}}
        },"definitions":{"Officials.Official":{"properties":{
            "VardsUzvards":{"type":"string"},"AmataKods":{"type":"string"},"AmataNosaukums":{"type":"string"},
            "DatumsNo":{"type":"string"},"PersonasKods":{"type":"string"}
        }}}}).to_string();
        for (route, body) in [
            ("/api/help/docs/default", spec.as_str()),
            (
                "/api/officials?aktuals=false&atgrieztIerakstus=1&izlaistIerakstus=0&vardsUzvards=A%26B",
                r#"[{"VardsUzvards":"Example","AmataKods":"01","AmataNosaukums":"Other","DatumsNo":"2024-01-01","PersonasKods":"private"}]"#,
            ),
            (
                "/api/doc/mnv6/42",
                r#"{"R1_1":1.20,"Rows":[{"Saturs":"private"}]}"#,
            ),
        ] {
            let headers: Vec<_> = reader
                .by_ref()
                .lines()
                .map(Result::unwrap)
                .take_while(|l| !l.is_empty())
                .collect();
            assert_eq!(headers[0], format!("GET {route} HTTP/1.1"));
            assert_eq!(
                headers.iter().any(|s| s == "authorization: Bearer dummy"),
                !route.contains("/help/")
            );
            write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let eds = Eds {
        http: Client::loopback(tcp),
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
        .read("GET /api/doc/mnv6/{id}", json!({"id":42}))
        .unwrap();
    assert_eq!(form["R1_1"].to_string(), "1.20");
    assert!(!form.to_string().contains("private"));
    server.join().unwrap();
}

use crate::eds::operation::{DELETE, SUBMIT};

fn lifecycle(op: &str, scenario: &str) -> Result<Value, Error> {
    let doc = json!({"Id":42,"DokumentaVeids":"MN","DokumentaVersija":"MNv6","Izveidots":"2026-01-01","StatussId":0,"Statuss":"ready","IrBridinajumi":true,"VarIesniegt":true,"VarDzest":true});
    let props:serde_json::Map<_,_>=doc.as_object().unwrap().iter().map(|(k,v)|(k.clone(),json!({"type":if v.is_string(){"string"}else if v.is_boolean(){"boolean"}else{"integer"}}))).chain([("Iesniegts".into(),json!({"type":"string"}))]).collect();
    let params =
        json!([{"name":"id","in":"path","type":"integer","format":"int32","required":true}]);
    let spec = json!({"swagger":"2.0","paths":{
        "/api/doc/{id}":{"get":{"parameters":params,"responses":{"200":{"schema":{"$ref":"#/definitions/Documents.Dokuments"}}}},"delete":{"parameters":params,"responses":{"204":{}}}},
        "/api/doc/{id}/submit":{"get":{"parameters":params,"responses":{"202":{}}}},
        "/api/doc/mnv6/{id}":{"get":{}}
    },"definitions":{"Documents.Dokuments":{"properties":props}}});
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (peer, _) = listener.accept().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let eds = Eds {
        http: Client::loopback(tcp),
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
    let server = std::thread::spawn(move || {
        let mut reader = BufReader::new(peer);
        for (path, status, body) in script {
            let headers: Vec<_> = reader
                .by_ref()
                .lines()
                .map(Result::unwrap)
                .take_while(|l| !l.is_empty())
                .collect();
            assert_eq!(headers[0], format!("{path} HTTP/1.1"));
            assert!(headers.iter().any(|h| h == "authorization: Bearer dummy"));
            if status == 0 {
                return;
            }
            write!(
                reader.get_mut(),
                "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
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
