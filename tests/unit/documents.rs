use super::*;
use crate::config::Settings;

#[test]
fn states_contract() {
    let eds = Eds::new(Settings {
        key: Some("dummy".into()),
        spec_file: None,
    })
    .unwrap();
    let request = eds.states_request().unwrap().build().unwrap();
    assert_eq!(request.method(), "GET");
    assert_eq!(
        request.url().as_str(),
        "https://eds.vid.gov.lv/api/doc/states"
    );
    assert_eq!(request.headers()["authorization"], "Bearer dummy");
    assert!(request.headers()["authorization"].is_sensitive());
    let states =
        decode(r#"[{"Key":1,"Value":"Kļūdains"},{"Key":5,"Value":"Iesniegts"}]"#.as_bytes())
            .unwrap();
    assert_eq!(states[0].name, "Kļūdains");
    assert_eq!(states[1].id, 5);
    assert_eq!(states[1].name, "Iesniegts");
    assert!(decode(b"[{}]").is_err());
}

fn query() -> DocumentQuery {
    DocumentQuery {
        limit: 1,
        offset: 0,
        created_from: None,
        created_until: None,
        document_type: None,
        status_id: None,
    }
}

#[test]
fn documents_request_encodes_filters() {
    let eds = Eds::new(Settings {
        key: Some("dummy".into()),
        spec_file: None,
    })
    .unwrap();
    let request = eds
        .documents_request(&DocumentQuery {
            limit: 10,
            offset: 20,
            status_id: Some(0),
            document_type: Some("A&B".into()),
            created_from: Some("2024-02-29".into()),
            created_until: None,
        })
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(request.method(), "GET");
    assert_eq!(
        request.url().as_str(),
        "https://eds.vid.gov.lv/api/doc?statussId=0&dokumentaVeidsKods=A%26B&izveidotsNo=2024-02-29&atgrieztIerakstus=10&izlaistIerakstus=20"
    );
}

#[test]
fn rejects_invalid_filters() {
    for input in [
        DocumentQuery {
            limit: 0,
            ..query()
        },
        DocumentQuery {
            limit: 101,
            ..query()
        },
        DocumentQuery {
            offset: -1,
            ..query()
        },
        DocumentQuery {
            offset: i32::MAX,
            ..query()
        },
        DocumentQuery {
            created_from: Some("2025-02-29".into()),
            ..query()
        },
        DocumentQuery {
            created_from: Some("2025-02-01".into()),
            created_until: Some("2025-01-31".into()),
            ..query()
        },
    ] {
        assert!(input.validate().is_err())
    }
}

#[test]
fn page_exposes_only_metadata() {
    let bytes=br#"[{"Id":42,"DokumentaVeids":"Example","Izveidots":"2025-01-01","StatussId":2,"Statuss":"Accepted","IrBridinajumi":false,"Papildinformacija":"private","Iesniegts":null}]"#;
    let page = decode_page(
        bytes,
        &DocumentQuery {
            offset: 3,
            ..query()
        },
    )
    .unwrap();
    assert_eq!(page.next_offset, Some(4));
    assert_eq!(page.documents[0].id, 42);
    assert!(!serde_json::to_string(&page).unwrap().contains("private"));
    assert_eq!(decode_page(b"[]", &query()).unwrap().next_offset, None);
    assert_eq!(
        decode_page(
            bytes,
            &DocumentQuery {
                limit: 10,
                ..query()
            }
        )
        .unwrap()
        .next_offset,
        None
    );
    assert!(decode_page(b"[{}]", &query()).is_err());
}
